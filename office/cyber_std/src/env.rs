//! No environment variables in the OS: every lookup says "not present".
use alloc::string::String;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VarError {
    NotPresent,
}

impl core::fmt::Display for VarError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("environment variable not found")
    }
}

impl core::error::Error for VarError {}

pub fn var<K: AsRef<str>>(_key: K) -> Result<String, VarError> {
    Err(VarError::NotPresent)
}

/// The program's arguments (the first is its name).
pub fn args() -> impl Iterator<Item = String> {
    cyber_user::args().map(String::from)
}

/// What the program runs on.
pub mod consts {
    pub const OS: &str = "cyber-universe";
    pub const ARCH: &str = "x86_64";
    pub const FAMILY: &str = "";
}
