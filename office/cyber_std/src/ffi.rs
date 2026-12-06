//! OS strings are UTF-8 strings in Cyber Universe OS: `OsStr` wraps `str`, `OsString` wraps `String`.
use alloc::borrow::{Cow, ToOwned};
use alloc::string::String;
use core::fmt;

#[repr(transparent)]
#[derive(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OsStr {
    inner: str,
}

impl OsStr {
    pub fn new<S: AsRef<str> + ?Sized>(s: &S) -> &OsStr {
        Self::from_str(s.as_ref())
    }
    pub(crate) fn from_str(s: &str) -> &OsStr {
        // SAFETY: OsStr is a transparent wrapper around str.
        unsafe { &*(s as *const str as *const OsStr) }
    }
    pub fn to_str(&self) -> Option<&str> {
        Some(&self.inner)
    }
    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.inner)
    }
    pub fn as_str(&self) -> &str {
        &self.inner
    }
    pub fn len(&self) -> usize {
        self.inner.len()
    }
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
    pub fn to_os_string(&self) -> OsString {
        OsString { inner: String::from(&self.inner) }
    }
    pub fn as_encoded_bytes(&self) -> &[u8] {
        self.inner.as_bytes()
    }
}

impl fmt::Debug for OsStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.inner, f)
    }
}

impl ToOwned for OsStr {
    type Owned = OsString;
    fn to_owned(&self) -> OsString {
        self.to_os_string()
    }
}

impl AsRef<OsStr> for OsStr {
    fn as_ref(&self) -> &OsStr {
        self
    }
}
impl AsRef<OsStr> for str {
    fn as_ref(&self) -> &OsStr {
        OsStr::from_str(self)
    }
}
impl AsRef<OsStr> for String {
    fn as_ref(&self) -> &OsStr {
        OsStr::from_str(self)
    }
}
impl PartialEq<str> for OsStr {
    fn eq(&self, o: &str) -> bool {
        &self.inner == o
    }
}
impl PartialEq<&str> for OsStr {
    fn eq(&self, o: &&str) -> bool {
        &self.inner == *o
    }
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OsString {
    inner: String,
}

impl OsString {
    pub fn new() -> OsString {
        OsString::default()
    }
    pub fn push<T: AsRef<OsStr>>(&mut self, s: T) {
        self.inner.push_str(&s.as_ref().inner)
    }
    pub fn as_os_str(&self) -> &OsStr {
        OsStr::from_str(&self.inner)
    }
    pub fn into_string(self) -> Result<String, OsString> {
        Ok(self.inner)
    }
    pub fn to_str(&self) -> Option<&str> {
        Some(&self.inner)
    }
    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.inner)
    }
}

impl core::ops::Deref for OsString {
    type Target = OsStr;
    fn deref(&self) -> &OsStr {
        self.as_os_str()
    }
}
impl core::borrow::Borrow<OsStr> for OsString {
    fn borrow(&self) -> &OsStr {
        self.as_os_str()
    }
}
impl AsRef<OsStr> for OsString {
    fn as_ref(&self) -> &OsStr {
        self.as_os_str()
    }
}
impl From<String> for OsString {
    fn from(s: String) -> OsString {
        OsString { inner: s }
    }
}
impl From<&str> for OsString {
    fn from(s: &str) -> OsString {
        OsString { inner: String::from(s) }
    }
}
impl fmt::Debug for OsString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.inner, f)
    }
}
impl PartialEq<str> for OsString {
    fn eq(&self, o: &str) -> bool {
        self.inner == o
    }
}
impl PartialEq<&str> for OsString {
    fn eq(&self, o: &&str) -> bool {
        self.inner == *o
    }
}
impl From<OsString> for String {
    fn from(s: OsString) -> String {
        s.inner
    }
}

impl<'a, 'b> PartialEq<&'b OsStr> for alloc::borrow::Cow<'a, OsStr> {
    fn eq(&self, other: &&'b OsStr) -> bool {
        **self == **other
    }
}
impl<'a> From<&'a OsStr> for alloc::borrow::Cow<'a, OsStr> {
    fn from(s: &'a OsStr) -> alloc::borrow::Cow<'a, OsStr> {
        alloc::borrow::Cow::Borrowed(s)
    }
}
impl<'a> From<OsString> for alloc::borrow::Cow<'a, OsStr> {
    fn from(s: OsString) -> alloc::borrow::Cow<'a, OsStr> {
        alloc::borrow::Cow::Owned(s)
    }
}
