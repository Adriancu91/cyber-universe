//! `std::fs` over the OS file calls: open / read / write at the position / seek / truncate / sync / create / remove /
//! rename / stat / list.
//!
//! What differs from a desktop OS, and how it is covered here:
//! - `rename` over an existing file: the OS refuses it, so the old file is first renamed to `<to>.inlocuit~`, then
//!   `from` takes its name, then the old one is removed. A power cut in between leaves `<to>` missing and the old copy
//!   next to it; every open / metadata / read of `<to>` puts that copy back first, so `<to>` is always either the old
//!   or the new content (the atomic replace K.G.B. relies on).
//! - file locks (`try_lock` / `lock`) are kept by this library for the program: one program per store at a time.
//! - a folder can be "opened" only to `sync_all` it (the OS writes the whole disk's cache).
use crate::ffi::OsString;
use crate::io::{self, Error, ErrorKind, Read, Seek, SeekFrom, Write, check};
use crate::path::{Path, PathBuf};
use crate::time::SystemTime;
use alloc::string::String;
use alloc::vec::Vec;

/// Suffix of the old copy kept while a file is replaced by `rename`.
const OLD: &str = ".inlocuit~";

fn os(p: &Path) -> &str {
    p.as_str()
}

/// Puts back the old copy of `path` if a replace was cut before the new file took its name.
fn heal(path: &str) {
    if cyber_user::stat(path) == cyber_user::E_NOT_FOUND {
        let old = alloc::format!("{}{}", path, OLD);
        if cyber_user::stat(&old) >= 0 {
            cyber_user::rename(&old, path);
        }
    }
}

/// Is `path` a folder (`Some(true)`), a file (`Some(false)`), or missing / an error.
fn kind(path: &str) -> io::Result<(bool, u64)> {
    heal(path);
    match cyber_user::stat(path) {
        cyber_user::E_IS_DIR => Ok((true, 0)),
        r => check(r).map(|n| (false, n)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileType {
    dir: bool,
}
impl FileType {
    pub fn is_dir(&self) -> bool {
        self.dir
    }
    pub fn is_file(&self) -> bool {
        !self.dir
    }
    pub fn is_symlink(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permissions {
    readonly: bool,
}
impl Permissions {
    pub fn readonly(&self) -> bool {
        self.readonly
    }
    pub fn set_readonly(&mut self, r: bool) {
        self.readonly = r;
    }
}

#[derive(Clone, Debug)]
pub struct Metadata {
    dir: bool,
    len: u64,
}
impl Metadata {
    pub fn len(&self) -> u64 {
        self.len
    }
    pub fn is_dir(&self) -> bool {
        self.dir
    }
    pub fn is_file(&self) -> bool {
        !self.dir
    }
    pub fn is_symlink(&self) -> bool {
        false
    }
    pub fn file_type(&self) -> FileType {
        FileType { dir: self.dir }
    }
    pub fn permissions(&self) -> Permissions {
        Permissions { readonly: false }
    }
    /// The OS does not give file times to programs yet: "unsupported", as std does where a time is missing.
    pub fn modified(&self) -> io::Result<SystemTime> {
        Err(ErrorKind::Unsupported.into())
    }
    pub fn created(&self) -> io::Result<SystemTime> {
        Err(ErrorKind::Unsupported.into())
    }
    pub fn accessed(&self) -> io::Result<SystemTime> {
        Err(ErrorKind::Unsupported.into())
    }
}

pub fn metadata<P: AsRef<Path>>(p: P) -> io::Result<Metadata> {
    kind(os(p.as_ref())).map(|(dir, len)| Metadata { dir, len })
}
pub fn symlink_metadata<P: AsRef<Path>>(p: P) -> io::Result<Metadata> {
    metadata(p)
}
pub fn exists<P: AsRef<Path>>(p: P) -> io::Result<bool> {
    match metadata(p) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

// ---- locks -------------------------------------------------------------------------------------------------------

static LOCKS: crate::sync::Mutex<Vec<String>> = crate::sync::Mutex::new(Vec::new());

#[derive(Debug)]
pub enum TryLockError {
    Error(Error),
    WouldBlock,
}
impl core::fmt::Display for TryLockError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            TryLockError::Error(e) => core::fmt::Display::fmt(e, f),
            TryLockError::WouldBlock => f.write_str("try_lock failed because the operation would block"),
        }
    }
}
impl core::error::Error for TryLockError {}
impl From<TryLockError> for Error {
    fn from(e: TryLockError) -> Error {
        match e {
            TryLockError::Error(e) => e,
            TryLockError::WouldBlock => ErrorKind::WouldBlock.into(),
        }
    }
}

// ---- File --------------------------------------------------------------------------------------------------------

pub struct File {
    /// The descriptor, or -1 for a folder opened only to sync it.
    fd: i64,
    path: String,
    append: bool,
    locked: core::cell::Cell<bool>,
}

impl core::fmt::Debug for File {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("File").field("fd", &self.fd).field("path", &self.path).finish()
    }
}

impl File {
    /// FAT32 keeps no permission bits (see `set_permissions`).
    pub fn set_permissions(&self, _perm: Permissions) -> io::Result<()> {
        Ok(())
    }
    pub fn open<P: AsRef<Path>>(p: P) -> io::Result<File> {
        OpenOptions::new().read(true).open(p)
    }
    pub fn create<P: AsRef<Path>>(p: P) -> io::Result<File> {
        OpenOptions::new().write(true).create(true).truncate(true).open(p)
    }
    pub fn create_new<P: AsRef<Path>>(p: P) -> io::Result<File> {
        OpenOptions::new().write(true).create_new(true).open(p)
    }
    pub fn options() -> OpenOptions {
        OpenOptions::new()
    }
    fn fd(&self) -> io::Result<i64> {
        if self.fd < 0 { Err(ErrorKind::IsADirectory.into()) } else { Ok(self.fd) }
    }
    pub fn sync_all(&self) -> io::Result<()> {
        check(cyber_user::sync(&self.path)).map(|_| ())
    }
    pub fn sync_data(&self) -> io::Result<()> {
        self.sync_all()
    }
    pub fn set_len(&self, len: u64) -> io::Result<()> {
        check(cyber_user::truncate(self.fd()?, len)).map(|_| ())
    }
    pub fn metadata(&self) -> io::Result<Metadata> {
        if self.fd < 0 {
            return Ok(Metadata { dir: true, len: 0 });
        }
        let fd = self.fd;
        let now = check(cyber_user::seek(fd, 0, 1))?;
        let len = check(cyber_user::seek(fd, 0, 2));
        check(cyber_user::seek(fd, now as i64, 0))?;
        Ok(Metadata { dir: false, len: len? })
    }
    pub fn try_clone(&self) -> io::Result<File> {
        let fd = if self.fd < 0 { -1 } else { check(cyber_user::open(&self.path))? as i64 };
        Ok(File { fd, path: self.path.clone(), append: self.append, locked: core::cell::Cell::new(false) })
    }
    /// Reads at `off` without moving the position (`FileExt::read_at` on Unix).
    pub fn read_at(&self, buf: &mut [u8], off: u64) -> io::Result<usize> {
        let fd = self.fd()?;
        let now = check(cyber_user::seek(fd, 0, 1))?;
        check(cyber_user::seek(fd, off as i64, 0))?;
        let r = check(cyber_user::read(fd, buf));
        check(cyber_user::seek(fd, now as i64, 0))?;
        r.map(|n| n as usize)
    }
    /// Writes at `off` without moving the position (`FileExt::write_at` on Unix).
    pub fn write_at(&self, buf: &[u8], off: u64) -> io::Result<usize> {
        let fd = self.fd()?;
        let now = check(cyber_user::seek(fd, 0, 1))?;
        check(cyber_user::seek(fd, off as i64, 0))?;
        let n = buf.len().min(64 * 1024);
        let r = check(cyber_user::write(fd as u64, &buf[..n]));
        check(cyber_user::seek(fd, now as i64, 0))?;
        r.map(|n| n as usize)
    }
    pub fn try_lock(&self) -> Result<(), TryLockError> {
        let mut l = LOCKS.lock().unwrap();
        if self.locked.get() {
            return Ok(());
        }
        if l.iter().any(|p| *p == self.path) {
            return Err(TryLockError::WouldBlock);
        }
        l.push(self.path.clone());
        self.locked.set(true);
        Ok(())
    }
    pub fn try_lock_shared(&self) -> Result<(), TryLockError> {
        self.try_lock()
    }
    pub fn lock(&self) -> io::Result<()> {
        loop {
            match self.try_lock() {
                Ok(()) => return Ok(()),
                Err(TryLockError::WouldBlock) => cyber_user::sleep_ms(10),
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
    }
    pub fn lock_shared(&self) -> io::Result<()> {
        self.lock()
    }
    pub fn unlock(&self) -> io::Result<()> {
        if self.locked.replace(false) {
            LOCKS.lock().unwrap().retain(|p| *p != self.path);
        }
        Ok(())
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = self.unlock();
        if self.fd >= 0 {
            cyber_user::close(self.fd);
        }
    }
}

impl Read for File {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        check(cyber_user::read(self.fd()?, buf)).map(|n| n as usize)
    }
}
impl Read for &File {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        check(cyber_user::read(self.fd()?, buf)).map(|n| n as usize)
    }
}
impl Write for &File {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let fd = self.fd()?;
        if self.append {
            check(cyber_user::seek(fd, 0, 2))?;
        }
        let n = buf.len().min(64 * 1024);
        check(cyber_user::write(fd as u64, &buf[..n])).map(|n| n as usize)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl Write for File {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&*self).write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl Seek for &File {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let (off, whence) = match pos {
            SeekFrom::Start(n) => (n as i64, 0),
            SeekFrom::Current(n) => (n, 1),
            SeekFrom::End(n) => (n, 2),
        };
        check(cyber_user::seek(self.fd()?, off, whence))
    }
}
impl Seek for File {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        (&*self).seek(pos)
    }
}

// ---- OpenOptions -------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct OpenOptions {
    read: bool,
    write: bool,
    append: bool,
    truncate: bool,
    create: bool,
    create_new: bool,
}

impl OpenOptions {
    pub fn new() -> OpenOptions {
        OpenOptions::default()
    }
    pub fn read(&mut self, v: bool) -> &mut Self {
        self.read = v;
        self
    }
    pub fn write(&mut self, v: bool) -> &mut Self {
        self.write = v;
        self
    }
    pub fn append(&mut self, v: bool) -> &mut Self {
        self.append = v;
        self
    }
    pub fn truncate(&mut self, v: bool) -> &mut Self {
        self.truncate = v;
        self
    }
    pub fn create(&mut self, v: bool) -> &mut Self {
        self.create = v;
        self
    }
    pub fn create_new(&mut self, v: bool) -> &mut Self {
        self.create_new = v;
        self
    }
    pub fn open<P: AsRef<Path>>(&self, p: P) -> io::Result<File> {
        let path = os(p.as_ref());
        let writes = self.write || self.append;
        if (self.create || self.create_new || self.truncate) && !writes {
            return Err(ErrorKind::InvalidInput.into());
        }
        match kind(path) {
            Ok((true, _)) if writes => return Err(ErrorKind::IsADirectory.into()),
            Ok((true, _)) => {
                return Ok(File { fd: -1, path: String::from(path), append: false, locked: core::cell::Cell::new(false) });
            }
            Ok(_) if self.create_new => return Err(ErrorKind::AlreadyExists.into()),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound && (self.create || self.create_new) => {
                check(cyber_user::create(path, false))?;
            }
            Err(e) => return Err(e),
        }
        let fd = check(cyber_user::open(path))? as i64;
        let f = File { fd, path: String::from(path), append: self.append, locked: core::cell::Cell::new(false) };
        if self.truncate && !self.append {
            f.set_len(0)?;
        }
        Ok(f)
    }
}

// ---- whole files and folders -------------------------------------------------------------------------------------

pub fn read<P: AsRef<Path>>(p: P) -> io::Result<Vec<u8>> {
    let mut f = File::open(p)?;
    let mut out = Vec::new();
    f.read_to_end(&mut out)?;
    Ok(out)
}
pub fn read_to_string<P: AsRef<Path>>(p: P) -> io::Result<String> {
    String::from_utf8(read(p)?).map_err(|_| ErrorKind::InvalidData.into())
}
pub fn write<P: AsRef<Path>, C: AsRef<[u8]>>(p: P, data: C) -> io::Result<()> {
    File::create(p)?.write_all(data.as_ref())
}
pub fn copy<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> io::Result<u64> {
    let data = read(from)?;
    write(to, &data)?;
    Ok(data.len() as u64)
}
pub fn create_dir<P: AsRef<Path>>(p: P) -> io::Result<()> {
    check(cyber_user::create(os(p.as_ref()), true)).map(|_| ())
}
pub fn create_dir_all<P: AsRef<Path>>(p: P) -> io::Result<()> {
    let p = p.as_ref();
    match kind(os(p)) {
        Ok((true, _)) => return Ok(()),
        Ok((false, _)) => return Err(ErrorKind::AlreadyExists.into()),
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        Err(_) => {}
    }
    if let Some(parent) = p.parent().filter(|q| !q.as_str().is_empty()) {
        create_dir_all(parent)?;
    }
    match create_dir(p) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists && p.is_dir() => Ok(()),
        r => r,
    }
}
pub fn remove_file<P: AsRef<Path>>(p: P) -> io::Result<()> {
    let path = os(p.as_ref());
    if kind(path)?.0 {
        return Err(ErrorKind::IsADirectory.into());
    }
    check(cyber_user::remove(path)).map(|_| ())
}
pub fn remove_dir<P: AsRef<Path>>(p: P) -> io::Result<()> {
    let path = os(p.as_ref());
    if !kind(path)?.0 {
        return Err(ErrorKind::NotADirectory.into());
    }
    check(cyber_user::remove(path)).map(|_| ())
}
pub fn remove_dir_all<P: AsRef<Path>>(p: P) -> io::Result<()> {
    let p = p.as_ref();
    for e in read_dir(p)? {
        let e = e?;
        if e.dir { remove_dir_all(e.path())? } else { remove_file(e.path())? }
    }
    remove_dir(p)
}

/// Renames `from` to `to`, replacing a file `to` (see the module documentation for how a cut replace is healed).
pub fn rename<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> io::Result<()> {
    let (from, to) = (os(from.as_ref()), os(to.as_ref()));
    kind(from)?;
    match kind(to) {
        Err(e) if e.kind() == ErrorKind::NotFound => return check(cyber_user::rename(from, to)).map(|_| ()),
        Err(e) => return Err(e),
        Ok((true, _)) => {
            // std replaces an empty folder; a full one is an error.
            remove_dir(to)?;
            return check(cyber_user::rename(from, to)).map(|_| ());
        }
        Ok((false, _)) => {}
    }
    let old = alloc::format!("{}{}", to, OLD);
    if cyber_user::stat(&old) >= 0 {
        check(cyber_user::remove(&old))?;
    }
    check(cyber_user::rename(to, &old))?;
    if let Err(e) = check(cyber_user::rename(from, to)) {
        cyber_user::rename(&old, to);
        return Err(e);
    }
    let _ = cyber_user::remove(&old);
    Ok(())
}

pub struct DirEntry {
    dir_path: PathBuf,
    name: String,
    dir: bool,
}
impl DirEntry {
    pub fn path(&self) -> PathBuf {
        self.dir_path.join(self.name.as_str())
    }
    pub fn file_name(&self) -> OsString {
        OsString::from(self.name.as_str())
    }
    pub fn file_type(&self) -> io::Result<FileType> {
        Ok(FileType { dir: self.dir })
    }
    pub fn metadata(&self) -> io::Result<Metadata> {
        metadata(self.path())
    }
}
impl core::fmt::Debug for DirEntry {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("DirEntry").field(&self.path()).finish()
    }
}

pub struct ReadDir {
    entries: alloc::vec::IntoIter<DirEntry>,
}
impl Iterator for ReadDir {
    type Item = io::Result<DirEntry>;
    fn next(&mut self) -> Option<io::Result<DirEntry>> {
        self.entries.next().map(Ok)
    }
}

/// The entries of a folder (the OS lists names one per line, `/` after a folder). The old copies kept while a file
/// is replaced (`*.inlocuit~`) are left out, as is the file they belong to when it is missing: they are put back first.
pub fn read_dir<P: AsRef<Path>>(p: P) -> io::Result<ReadDir> {
    let p = p.as_ref();
    let path = os(p);
    if !kind(path)?.0 {
        return Err(ErrorKind::NotADirectory.into());
    }
    let mut buf = alloc::vec![0u8; 16 * 1024];
    let text = loop {
        let n = check(cyber_user::list(path, &mut buf))? as usize;
        if n < buf.len() {
            buf.truncate(n);
            break buf;
        }
        let bigger = buf.len() * 4;
        buf = alloc::vec![0u8; bigger];
    };
    let text = core::str::from_utf8(&text).map_err(|_| Error::from(ErrorKind::InvalidData))?;
    let mut healed = false;
    for line in text.lines() {
        if let Some(base) = line.strip_suffix(OLD) {
            heal(&alloc::format!("{}/{}", path.trim_end_matches('/'), base));
            healed = true;
        }
    }
    if healed {
        return read_dir(p);
    }
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\0');
        if line.is_empty() || line == "./" || line == "../" {
            continue;
        }
        let (name, dir) = match line.strip_suffix('/') {
            Some(n) => (n, true),
            None => (line, false),
        };
        entries.push(DirEntry { dir_path: p.to_path_buf(), name: String::from(name), dir });
    }
    Ok(ReadDir { entries: entries.into_iter() })
}

/// FAT32 has no links: every path is "not a link".
pub fn read_link<P: AsRef<Path>>(p: P) -> io::Result<PathBuf> {
    metadata(p)?;
    Err(io::Error::new(ErrorKind::InvalidInput, "not a symbolic link"))
}
/// FAT32 keeps no permission bits; the OS's own rights (P6-TUF) decide, so this only checks that the path exists.
pub fn set_permissions<P: AsRef<Path>>(p: P, _perm: Permissions) -> io::Result<()> {
    metadata(p).map(|_| ())
}

pub fn canonicalize<P: AsRef<Path>>(p: P) -> io::Result<PathBuf> {
    let abs = crate::path::absolute(p)?;
    metadata(&abs)?;
    Ok(abs)
}
