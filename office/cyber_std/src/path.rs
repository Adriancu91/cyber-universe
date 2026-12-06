//! Paths are UTF-8 strings with `/` in Cyber Universe OS. `Path` wraps `str`, `PathBuf` wraps `String`.
use crate::ffi::{OsStr, OsString};
use alloc::borrow::{Cow, ToOwned};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

pub const MAIN_SEPARATOR: char = '/';
pub const MAIN_SEPARATOR_STR: &str = "/";

#[repr(transparent)]
#[derive(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Path {
    inner: str,
}

/// One part of a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Component<'a> {
    /// Never produced: Cyber Universe paths have no drive letters. Kept so code written for Windows compiles.
    Prefix(PrefixComponent<'a>),
    RootDir,
    CurDir,
    ParentDir,
    Normal(&'a OsStr),
}

/// A Windows drive prefix (`C:`); see `Component::Prefix`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PrefixComponent<'a> {
    raw: &'a OsStr,
}
impl<'a> PrefixComponent<'a> {
    pub fn as_os_str(&self) -> &'a OsStr {
        self.raw
    }
}

impl<'a> Component<'a> {
    pub fn as_os_str(self) -> &'a OsStr {
        match self {
            Component::Prefix(p) => p.as_os_str(),
            Component::RootDir => OsStr::from_str("/"),
            Component::CurDir => OsStr::from_str("."),
            Component::ParentDir => OsStr::from_str(".."),
            Component::Normal(s) => s,
        }
    }
}

impl AsRef<Path> for Component<'_> {
    fn as_ref(&self) -> &Path {
        Path::new(self.as_os_str().as_str())
    }
}

impl Path {
    pub fn new<S: AsRef<OsStr> + ?Sized>(s: &S) -> &Path {
        Self::from_str(s.as_ref().as_str())
    }
    fn from_str(s: &str) -> &Path {
        // SAFETY: Path is a transparent wrapper around str.
        unsafe { &*(s as *const str as *const Path) }
    }
    pub fn as_os_str(&self) -> &OsStr {
        OsStr::from_str(&self.inner)
    }
    pub fn to_str(&self) -> Option<&str> {
        Some(&self.inner)
    }
    pub fn as_str(&self) -> &str {
        &self.inner
    }
    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.inner)
    }
    pub fn to_path_buf(&self) -> PathBuf {
        PathBuf { inner: String::from(&self.inner) }
    }
    pub fn display(&self) -> Display<'_> {
        Display { path: self }
    }
    pub fn is_absolute(&self) -> bool {
        self.inner.starts_with('/')
    }
    pub fn is_relative(&self) -> bool {
        !self.is_absolute()
    }
    pub fn has_root(&self) -> bool {
        self.is_absolute()
    }
    /// The path without trailing slashes (but "/" stays "/").
    fn trimmed(&self) -> &str {
        let t = self.inner.trim_end_matches('/');
        if t.is_empty() && self.inner.starts_with('/') { "/" } else { t }
    }
    pub fn parent(&self) -> Option<&Path> {
        let t = self.trimmed();
        if t == "/" || t.is_empty() {
            return None;
        }
        match t.rfind('/') {
            Some(0) => Some(Path::from_str("/")),
            Some(i) => Some(Path::from_str(t[..i].trim_end_matches('/')).or_root()),
            None => Some(Path::from_str("")),
        }
    }
    fn or_root(&self) -> &Path {
        if self.inner.is_empty() { Path::from_str("/") } else { self }
    }
    pub fn file_name(&self) -> Option<&OsStr> {
        match self.components().next_back() {
            Some(Component::Normal(s)) => Some(s),
            _ => None,
        }
    }
    pub fn file_stem(&self) -> Option<&OsStr> {
        let name = self.file_name()?.as_str();
        if name.starts_with('.') && name[1..].find('.').is_none() {
            return Some(OsStr::from_str(name));
        }
        Some(OsStr::from_str(match name.rfind('.') {
            Some(0) | None => name,
            Some(i) => &name[..i],
        }))
    }
    pub fn extension(&self) -> Option<&OsStr> {
        let name = self.file_name()?.as_str();
        match name.rfind('.') {
            Some(0) | None => None,
            Some(i) => Some(OsStr::from_str(&name[i + 1..])),
        }
    }
    pub fn join<P: AsRef<Path>>(&self, p: P) -> PathBuf {
        let mut b = self.to_path_buf();
        b.push(p);
        b
    }
    pub fn with_extension<S: AsRef<OsStr>>(&self, ext: S) -> PathBuf {
        let mut b = self.to_path_buf();
        b.set_extension(ext);
        b
    }
    pub fn with_file_name<S: AsRef<OsStr>>(&self, name: S) -> PathBuf {
        let mut b = self.to_path_buf();
        b.set_file_name(name);
        b
    }
    pub fn components(&self) -> Components<'_> {
        let mut parts = Vec::new();
        if self.inner.starts_with('/') {
            parts.push(Component::RootDir);
        }
        for (i, p) in self.inner.split('/').enumerate() {
            match p {
                "" => {}
                "." if i == 0 => parts.push(Component::CurDir),
                "." => {}
                ".." => parts.push(Component::ParentDir),
                n => parts.push(Component::Normal(OsStr::from_str(n))),
            }
        }
        Components { parts: parts.into_iter() }
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &OsStr> {
        self.components().map(Component::as_os_str)
    }
    pub fn starts_with<P: AsRef<Path>>(&self, base: P) -> bool {
        let mut a = self.components();
        for c in base.as_ref().components() {
            if a.next() != Some(c) {
                return false;
            }
        }
        true
    }
    pub fn ends_with<P: AsRef<Path>>(&self, child: P) -> bool {
        let mut a = self.components();
        for c in child.as_ref().components().rev() {
            if a.next_back() != Some(c) {
                return false;
            }
        }
        true
    }
    pub fn strip_prefix<P: AsRef<Path>>(&self, base: P) -> Result<&Path, StripPrefixError> {
        let base = base.as_ref();
        if !self.starts_with(base) {
            return Err(StripPrefixError(()));
        }
        let n = base.components().count();
        let mut rest = &self.inner;
        // Skip `n` components of `self` (the same ones as `base`), with their slashes.
        let mut skipped = 0;
        if rest.starts_with('/') && n > 0 {
            rest = rest.trim_start_matches('/');
            skipped = 1;
        }
        while skipped < n {
            rest = rest.trim_start_matches('/');
            let end = rest.find('/').unwrap_or(rest.len());
            if &rest[..end] == "." {
                rest = &rest[end..];
                continue;
            }
            rest = &rest[end..];
            skipped += 1;
        }
        Ok(Path::from_str(rest.trim_start_matches('/')))
    }
    // File-system questions.
    pub fn exists(&self) -> bool {
        crate::fs::metadata(self).is_ok()
    }
    pub fn try_exists(&self) -> crate::io::Result<bool> {
        Ok(self.exists())
    }
    pub fn is_file(&self) -> bool {
        crate::fs::metadata(self).map(|m| m.is_file()).unwrap_or(false)
    }
    pub fn is_dir(&self) -> bool {
        crate::fs::metadata(self).map(|m| m.is_dir()).unwrap_or(false)
    }
    pub fn metadata(&self) -> crate::io::Result<crate::fs::Metadata> {
        crate::fs::metadata(self)
    }
    pub fn symlink_metadata(&self) -> crate::io::Result<crate::fs::Metadata> {
        crate::fs::symlink_metadata(self)
    }
    pub fn canonicalize(&self) -> crate::io::Result<PathBuf> {
        crate::fs::canonicalize(self)
    }
    pub fn read_link(&self) -> crate::io::Result<PathBuf> {
        crate::fs::read_link(self)
    }
    pub fn is_symlink(&self) -> bool {
        false
    }
    pub fn read_dir(&self) -> crate::io::Result<crate::fs::ReadDir> {
        crate::fs::read_dir(self)
    }
}

pub struct Components<'a> {
    parts: alloc::vec::IntoIter<Component<'a>>,
}

impl<'a> Iterator for Components<'a> {
    type Item = Component<'a>;
    fn next(&mut self) -> Option<Component<'a>> {
        self.parts.next()
    }
}
impl<'a> DoubleEndedIterator for Components<'a> {
    fn next_back(&mut self) -> Option<Component<'a>> {
        self.parts.next_back()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StripPrefixError(());

impl fmt::Display for StripPrefixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("prefix not found")
    }
}
impl core::error::Error for StripPrefixError {}

pub struct Display<'a> {
    path: &'a Path,
}
impl fmt::Display for Display<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.path.inner)
    }
}
impl fmt::Debug for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.inner, f)
    }
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PathBuf {
    inner: String,
}

impl PathBuf {
    pub fn new() -> PathBuf {
        PathBuf::default()
    }
    pub fn as_path(&self) -> &Path {
        Path::from_str(&self.inner)
    }
    pub fn push<P: AsRef<Path>>(&mut self, p: P) {
        let p = &p.as_ref().inner;
        if p.starts_with('/') {
            self.inner.clear();
        } else if !self.inner.is_empty() && !self.inner.ends_with('/') {
            self.inner.push('/');
        }
        self.inner.push_str(p);
    }
    pub fn pop(&mut self) -> bool {
        match self.as_path().parent().map(|p| p.inner.len()) {
            Some(n) => {
                self.inner.truncate(n);
                true
            }
            None => false,
        }
    }
    pub fn set_file_name<S: AsRef<OsStr>>(&mut self, name: S) {
        if self.as_path().file_name().is_some() {
            self.pop();
        }
        self.push(Path::new(name.as_ref().as_str()));
    }
    pub fn set_extension<S: AsRef<OsStr>>(&mut self, ext: S) -> bool {
        let Some(stem) = self.as_path().file_stem().map(|s| String::from(s.as_str())) else { return false };
        let ext = ext.as_ref().as_str();
        let mut name = stem;
        if !ext.is_empty() {
            name.push('.');
            name.push_str(ext);
        }
        self.set_file_name(name.as_str());
        true
    }
    pub fn into_os_string(self) -> OsString {
        OsString::from(self.inner)
    }
    pub fn as_mut_os_string(&mut self) -> &mut String {
        &mut self.inner
    }
}

impl core::ops::Deref for PathBuf {
    type Target = Path;
    fn deref(&self) -> &Path {
        self.as_path()
    }
}
impl core::borrow::Borrow<Path> for PathBuf {
    fn borrow(&self) -> &Path {
        self.as_path()
    }
}
impl ToOwned for Path {
    type Owned = PathBuf;
    fn to_owned(&self) -> PathBuf {
        self.to_path_buf()
    }
}
impl fmt::Debug for PathBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.inner, f)
    }
}

macro_rules! as_ref_path {
    ($($t:ty),*) => {$(
        impl AsRef<Path> for $t {
            fn as_ref(&self) -> &Path {
                Path::from_str(AsRef::<OsStr>::as_ref(self).as_str())
            }
        }
    )*};
}
as_ref_path!(str, String, OsStr, OsString);

impl AsRef<Path> for Path {
    fn as_ref(&self) -> &Path {
        self
    }
}
impl AsRef<Path> for PathBuf {
    fn as_ref(&self) -> &Path {
        self.as_path()
    }
}
impl AsRef<OsStr> for Path {
    fn as_ref(&self) -> &OsStr {
        self.as_os_str()
    }
}
impl AsRef<OsStr> for PathBuf {
    fn as_ref(&self) -> &OsStr {
        self.as_os_str()
    }
}
impl From<String> for PathBuf {
    fn from(s: String) -> PathBuf {
        PathBuf { inner: s }
    }
}
impl From<&str> for PathBuf {
    fn from(s: &str) -> PathBuf {
        PathBuf { inner: String::from(s) }
    }
}
impl From<OsString> for PathBuf {
    fn from(s: OsString) -> PathBuf {
        PathBuf { inner: s.into() }
    }
}
impl<T: ?Sized + AsRef<OsStr>> From<&T> for PathBuf
where
    T: NotStr,
{
    fn from(s: &T) -> PathBuf {
        PathBuf { inner: String::from(s.as_ref().as_str()) }
    }
}
/// Keeps the blanket `From<&T>` above apart from `From<&str>`.
pub trait NotStr {}
impl NotStr for Path {}
impl NotStr for PathBuf {}
impl NotStr for OsStr {}
impl NotStr for OsString {}
impl NotStr for String {}

impl<'a> From<&'a Path> for Cow<'a, Path> {
    fn from(p: &'a Path) -> Cow<'a, Path> {
        Cow::Borrowed(p)
    }
}
impl From<PathBuf> for Cow<'_, Path> {
    fn from(p: PathBuf) -> Self {
        Cow::Owned(p)
    }
}
impl<P: AsRef<Path>> core::iter::FromIterator<P> for PathBuf {
    fn from_iter<I: IntoIterator<Item = P>>(iter: I) -> PathBuf {
        let mut b = PathBuf::new();
        for p in iter {
            b.push(p);
        }
        b
    }
}
impl<P: AsRef<Path>> core::iter::Extend<P> for PathBuf {
    fn extend<I: IntoIterator<Item = P>>(&mut self, iter: I) {
        for p in iter {
            self.push(p);
        }
    }
}
impl PartialEq<Path> for PathBuf {
    fn eq(&self, o: &Path) -> bool {
        self.as_path() == o
    }
}
impl PartialEq<PathBuf> for Path {
    fn eq(&self, o: &PathBuf) -> bool {
        self == o.as_path()
    }
}
impl PartialEq<&Path> for PathBuf {
    fn eq(&self, o: &&Path) -> bool {
        self.as_path() == *o
    }
}

/// The absolute form of `p`: a relative path is taken from the root ("/"), the only working folder the OS has.
pub fn absolute<P: AsRef<Path>>(p: P) -> crate::io::Result<PathBuf> {
    let p = p.as_ref();
    let mut out = PathBuf::from("/");
    for c in p.components() {
        match c {
            Component::Prefix(_) | Component::RootDir | Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(n) => out.push(n.as_str()),
        }
    }
    Ok(out)
}

/// Paths are written as their text, as std does on Windows / Linux (same JSON in the K.G.B. formats).
impl serde::Serialize for Path {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.inner)
    }
}
impl serde::Serialize for PathBuf {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.inner)
    }
}
impl<'de> serde::Deserialize<'de> for PathBuf {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<PathBuf, D::Error> {
        <String as serde::Deserialize>::deserialize(d).map(PathBuf::from)
    }
}
