//! The common layer for files: paths, errors, the `FileSystem` interface and the mount table.
//! Every path is absolute (`/bin/hello`); a file system mounted at `/disk` sees `/disk/a.txt` as `/a.txt`.

use alloc::{boxed::Box, string::String, sync::Arc, vec::Vec};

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
    /// Z9-1 (e25-revizie-os): when the files `name` and `other` share their data (a rename cut in the middle leaves one
    /// file with two names), removes only the name `name` and returns true; otherwise changes nothing and returns false.
    /// File systems whose rename cannot leave two names keep this default.
    fn drop_name_if_shared(&self, _name: &[&str], _other: &[&str]) -> Result<bool, FsError> {
        Ok(false)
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

/// P6-512: one mounted file system with its own lock. An operation on one disk does not wait for another disk: at the
/// 1.6 run a write to the stick never came back, and with one lock for all of them the own disk stopped too.
struct Volume {
    busy: crate::sched::Mutex<()>,
    fs: Box<dyn FileSystem>,
}

struct Mount {
    at: Vec<String>,
    vol: Arc<Volume>,
}

/// The mount table. Held only to find a volume, never during an operation on a disk.
static MOUNTS: crate::sched::Mutex<Vec<Mount>> = crate::sched::Mutex::new(Vec::new());

/// The volume that holds `parts` (longest matching mount point), and how many of the parts are its mount point.
fn find(parts: &[&str]) -> Result<(Arc<Volume>, usize), FsError> {
    let mounts = MOUNTS.lock();
    let m = mounts
        .iter()
        .filter(|m| m.at.len() <= parts.len() && m.at.iter().zip(parts).all(|(a, b)| a == b))
        .max_by_key(|m| m.at.len())
        .ok_or(FsError::NotFound)?;
    Ok((m.vol.clone(), m.at.len()))
}

/// P6-98: no file-system operation is under way right now (for the panic handler, which must never wait for a lock).
pub fn idle() -> bool {
    MOUNTS.try_lock().is_some_and(|mounts| mounts.iter().all(|m| m.vol.busy.try_lock().is_some()))
}

/// P6-146 (C-158 point 7): flushes every mounted file system (the disk caches), without waiting for a lock: one
/// `(mount point, result)` per mount, the result `None` when an operation is under way on that one (P6-512: the others
/// are still flushed). `None` for all = the mount table itself is taken.
#[allow(clippy::type_complexity)]
pub fn flush_all() -> Option<Vec<(String, Option<Result<(), FsError>>)>> {
    let mounts = MOUNTS.try_lock()?;
    Some(
        mounts
            .iter()
            .map(|m| {
                let at = if m.at.is_empty() { String::from("/") } else { alloc::format!("/{}", m.at.join("/")) };
                let free = m.vol.busy.try_lock();
                (at, free.map(|_held| m.vol.fs.flush()))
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
    MOUNTS.lock().iter().any(|m| m.at.iter().map(String::as_str).eq(parts.iter().copied()) && m.vol.fs.writable())
}

/// Makes `fs` visible at the directory `at` (`/` for the root file system).
pub fn mount(at: &str, fs: Box<dyn FileSystem>) -> Result<(), FsError> {
    let at: Vec<String> = components(at)?.into_iter().map(String::from).collect();
    MOUNTS.lock().push(Mount { at, vol: Arc::new(Volume { busy: crate::sched::Mutex::new(()), fs }) });
    Ok(())
}

/// P6-551: makes the file system mounted exactly at `from` visible at `at` too (one volume, one lock).
pub fn mount_again(from: &str, at: &str) -> Result<(), FsError> {
    let from = components(from)?;
    let at: Vec<String> = components(at)?.into_iter().map(String::from).collect();
    let mut mounts = MOUNTS.lock();
    let vol = mounts
        .iter()
        .find(|m| m.at.iter().map(String::as_str).eq(from.iter().copied()))
        .map(|m| m.vol.clone())
        .ok_or(FsError::NotFound)?;
    mounts.push(Mount { at, vol });
    Ok(())
}

/// P6-551: whether `a` and `b` are the same place of the same volume (the OS started from its own disk: `/usb/x` is
/// `/disk/x`). Compared without regard to case, as FAT does.
pub fn same_place(a: &str, b: &str) -> bool {
    let (Ok(pa), Ok(pb)) = (components(a), components(b)) else { return false };
    let (Ok((va, na)), Ok((vb, nb))) = (find(&pa), find(&pb)) else { return false };
    Arc::ptr_eq(&va, &vb) && pa.len() - na == pb.len() - nb && pa[na..].iter().zip(&pb[nb..]).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

/// Runs `f` with the file system that holds both `a` and `b` and the two paths inside it; `InvalidPath` if they are
/// on different file systems.
pub fn with_fs2<R>(a: &str, b: &str, f: impl FnOnce(&dyn FileSystem, &[&str], &[&str]) -> Result<R, FsError>) -> Result<R, FsError> {
    let (pa, pb) = (components(a)?, components(b)?);
    let ((va, na), (vb, nb)) = (find(&pa)?, find(&pb)?);
    if !Arc::ptr_eq(&va, &vb) {
        return Err(FsError::InvalidPath);
    }
    let _busy = va.busy.lock();
    f(va.fs.as_ref(), &pa[na..], &pb[nb..])
}

/// Runs `f` with the file system that holds `path` (longest matching mount point) and the path inside it.
pub fn with_fs<R>(path: &str, f: impl FnOnce(&dyn FileSystem, &[&str]) -> Result<R, FsError>) -> Result<R, FsError> {
    let parts = components(path)?;
    let (vol, n) = find(&parts)?;
    let _busy = vol.busy.lock();
    f(vol.fs.as_ref(), &parts[n..])
}
