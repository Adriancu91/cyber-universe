//! The common layer for files: paths, errors, the `FileSystem` interface and the mount table.
//! Every path is absolute (`/bin/hello`); a file system mounted at `/disk` sees `/disk/a.txt` as `/a.txt`.

use alloc::{boxed::Box, string::String, vec::Vec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsError {
    NotFound,
    NotADirectory,
    IsADirectory,
    AlreadyExists,
    NotEmpty,
    InvalidPath,
    ReadOnly,
    NoSpace,
    /// The disk refused a read or a write.
    Io,
}

impl FsError {
    pub fn message(self) -> &'static str {
        match self {
            FsError::NotFound => "nu exista",
            FsError::NotADirectory => "nu e director",
            FsError::IsADirectory => "e director",
            FsError::AlreadyExists => "exista deja",
            FsError::NotEmpty => "directorul nu e gol",
            FsError::InvalidPath => "cale invalida",
            FsError::ReadOnly => "doar citire",
            FsError::NoSpace => "nu mai e loc pe disc",
            FsError::Io => "eroare de citire sau scriere pe disc",
        }
    }
}

/// Operations every file system provides. Paths given to it are relative to its mount point and
/// already split into components (no empty parts, no `.` or `..`).
pub trait FileSystem: Send + Sync {
    fn kind(&self, path: &[&str]) -> Result<Kind, FsError>;
    fn size(&self, path: &[&str]) -> Result<u64, FsError>;
    /// Reads from `offset` into `buf`; returns the number of bytes read (0 at the end of the file).
    fn read(&self, path: &[&str], offset: u64, buf: &mut [u8]) -> Result<usize, FsError>;
    /// Writes `data` at `offset`, growing the file if needed.
    fn write(&self, path: &[&str], offset: u64, data: &[u8]) -> Result<usize, FsError>;
    fn create(&self, path: &[&str], kind: Kind) -> Result<(), FsError>;
    fn list(&self, path: &[&str]) -> Result<Vec<(String, Kind)>, FsError>;
    fn remove(&self, path: &[&str]) -> Result<(), FsError>;
    /// Gives the file `from` the name `to` (both in this file system; `to` must not exist). File systems that
    /// cannot rename keep this default.
    fn rename(&self, _from: &[&str], _to: &[&str]) -> Result<(), FsError> {
        Err(FsError::ReadOnly)
    }
    /// Writes out everything the disk under the file system still holds in its cache.
    fn flush(&self) -> Result<(), FsError> {
        Ok(())
    }
    /// P6-TUF-14: (total bytes, free bytes) of the volume; `None` for file systems in memory.
    fn space(&self) -> Option<(u64, u64)> {
        None
    }
    /// P6-TUF-86: makes the file exactly `len` bytes long (shorter: the end is dropped; longer: zeros). File systems
    /// that cannot keep this default.
    fn truncate(&self, _path: &[&str], _len: u64) -> Result<(), FsError> {
        Err(FsError::ReadOnly)
    }
    /// P6-TUF-81: whether writes can succeed (FAT32 needs `cyber.rw`); file systems in memory keep this default.
    fn writable(&self) -> bool {
        true
    }
}

/// Splits an absolute path into components, resolving `.` and `..`.
pub fn components(path: &str) -> Result<Vec<&str>, FsError> {
    if !path.starts_with('/') {
        return Err(FsError::InvalidPath);
    }
    let mut parts = Vec::new();
    for c in path.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            c => parts.push(c),
        }
    }
    Ok(parts)
}

struct Mount {
    at: Vec<String>,
    fs: Box<dyn FileSystem>,
}

static MOUNTS: crate::sched::Mutex<Vec<Mount>> = crate::sched::Mutex::new(Vec::new());

/// P6-98: no file-system operation is under way right now (for the panic handler, which must never wait for a lock).
pub fn idle() -> bool {
    MOUNTS.try_lock().is_some()
}

/// P6-146 (C-158 point 7): flushes every mounted file system (the disk caches), without waiting for the lock: `None`
/// when a file-system operation is under way (a restart in the middle of a write skips the flush and says so).
/// Otherwise one `(mount point, result)` per mount.
pub fn flush_all() -> Option<Vec<(String, Result<(), FsError>)>> {
    let mounts = MOUNTS.try_lock()?;
    Some(
        mounts
            .iter()
            .map(|m| {
                let at = if m.at.is_empty() { String::from("/") } else { alloc::format!("/{}", m.at.join("/")) };
                (at, m.fs.flush())
            })
            .collect(),
    )
}

/// P6-TUF-81: whether `path` is on a mounted disk (anything but the root file system in memory).
pub fn on_disk(path: &str) -> bool {
    let Ok(parts) = components(path) else { return true };
    let mounts = MOUNTS.lock();
    mounts
        .iter()
        .filter(|m| m.at.len() <= parts.len() && m.at.iter().zip(&parts).all(|(a, b)| a == b))
        .max_by_key(|m| m.at.len())
        .is_some_and(|m| !m.at.is_empty())
}

/// P6-TUF-81: whether a disk is mounted exactly at `at` and can be written.
pub fn writable(at: &str) -> bool {
    let Ok(parts) = components(at) else { return false };
    if parts.is_empty() {
        return false;
    }
    MOUNTS.lock().iter().any(|m| m.at.iter().map(String::as_str).eq(parts.iter().copied()) && m.fs.writable())
}

/// Makes `fs` visible at the directory `at` (`/` for the root file system).
pub fn mount(at: &str, fs: Box<dyn FileSystem>) -> Result<(), FsError> {
    let at: Vec<String> = components(at)?.into_iter().map(String::from).collect();
    MOUNTS.lock().push(Mount { at, fs });
    Ok(())
}

/// Runs `f` with the file system that holds both `a` and `b` and the two paths inside it; `InvalidPath` if they are
/// on different file systems.
pub fn with_fs2<R>(a: &str, b: &str, f: impl FnOnce(&dyn FileSystem, &[&str], &[&str]) -> Result<R, FsError>) -> Result<R, FsError> {
    let (pa, pb) = (components(a)?, components(b)?);
    let mounts = MOUNTS.lock();
    let best = |parts: &[&str]| {
        mounts
            .iter()
            .enumerate()
            .filter(|(_, m)| m.at.len() <= parts.len() && m.at.iter().zip(parts).all(|(x, y)| x == y))
            .max_by_key(|(_, m)| m.at.len())
            .map(|(i, _)| i)
    };
    let (ia, ib) = (best(&pa).ok_or(FsError::NotFound)?, best(&pb).ok_or(FsError::NotFound)?);
    if ia != ib {
        return Err(FsError::InvalidPath);
    }
    let m = &mounts[ia];
    f(m.fs.as_ref(), &pa[m.at.len()..], &pb[m.at.len()..])
}

/// Runs `f` with the file system that holds `path` (longest matching mount point) and the path inside it.
pub fn with_fs<R>(path: &str, f: impl FnOnce(&dyn FileSystem, &[&str]) -> Result<R, FsError>) -> Result<R, FsError> {
    let parts = components(path)?;
    let mounts = MOUNTS.lock();
    let best = mounts
        .iter()
        .filter(|m| m.at.len() <= parts.len() && m.at.iter().zip(&parts).all(|(a, b)| a == b))
        .max_by_key(|m| m.at.len())
        .ok_or(FsError::NotFound)?;
    f(best.fs.as_ref(), &parts[best.at.len()..])
}
