//! Which paths the bridge may touch. Everything not listed here does not exist for it.

use alloc::string::String;

/// Folders whose content may be listed and read.
/// P6-583 (C-206 p. 5): also `/usb/antrenare` (the data and the packages on the stick).
pub const READ_DIRS: &[&str] = &["/disk/raport", "/disk/punte", "/disk/antrenare", "/usb/raport", "/usb/auto", "/usb/antrenare"];
/// Single files that may be read. P6-583: the emergency stop's journal on the stick (C-200; the rest of `/usb/hub` holds
/// Adrian's keys and stays out).
pub const READ_FILES: &[&str] = &["/usb/versiune", "/usb/hub/urgenta.txt"];
/// The only folder `scrie` may create files in.
pub const WRITE_DIR: &str = "/disk/punte";
/// The folders `copiaza` may create files in.
pub const COPY_DIRS: &[&str] = &["/disk/punte", "/usb/punte"];
/// A file being written has this ending until it is whole and read back; nobody may ask for such a name.
pub const UNFINISHED: &str = ".punte-nou";

const MAX_PATH: usize = 240;
const MAX_NAME: usize = 100;

/// A path in its only accepted form. Stricter than `rights::canonical`: `..`, `.`, empty parts, control characters and the
/// characters or endings FAT and Windows read differently are refused, not repaired, so one file has one spelling
/// (except for letter case, which the file systems ignore and `lower` removes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    /// As asked: used to create a file.
    pub text: String,
    /// Lower case: used by every check.
    pub lower: String,
}

impl Path {
    pub fn new(text: &str) -> Option<Path> {
        let rest = text.strip_prefix('/')?;
        if text.len() > MAX_PATH || !rest.split('/').all(name_ok) {
            return None;
        }
        Some(Path { text: text.into(), lower: text.to_ascii_lowercase() })
    }

    pub fn readable(&self) -> bool {
        READ_FILES.contains(&self.lower.as_str()) || READ_DIRS.iter().any(|d| self.lower == *d || below(&self.lower, d))
    }

    pub fn writable(&self) -> bool {
        below(&self.lower, WRITE_DIR) && !self.lower.ends_with(UNFINISHED)
    }

    pub fn copy_target(&self) -> bool {
        COPY_DIRS.iter().any(|d| below(&self.lower, d)) && !self.lower.ends_with(UNFINISHED)
    }
}

/// Strictly below the folder (not the folder itself, not a name that only starts the same).
fn below(path: &str, dir: &str) -> bool {
    path.strip_prefix(dir).is_some_and(|r| r.len() > 1 && r.starts_with('/'))
}

/// One part of a path.
pub fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with(' ')
        && !name.ends_with([' ', '.']) // covers `.` and `..`
        && !name.chars().any(|c| c.is_control() || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || invisible(c))
}

/// Characters that change how a name looks without being seen (direction marks, zero-width, BOM).
fn invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}
