//! The remote screen's copied text and files (hub `telecomanda/PROTOCOL.md` §10), for a page that greeted with
//! `salut 1 cec3`. The rows, their limits and their sums: `telecomanda/schimb`; here is what it asks of the OS: the copy
//! memory (`ui::clip`) and one folder, the one files from afar already land in (`telecomanda::FILES_IN`).
//!
//! Who may send the rows is decided before, in `telecomanda.rs` (`Control::line`), by the rule of the old ones (`primeste`,
//! `copiaza`). The rule about names that look like a secret is also the old one, both ways.
//!
//! A file on its way is `telecomanda.part` in that folder until it is whole; it is never listed, and one left by a power cut
//! is deleted at the first row of the next session with control.

use super::telecomanda::{FILES_IN, is_secret};
use crate::fs::{self, Kind};
use crate::ui::clip;
use alloc::{format, string::String, vec, vec::Vec};
use cyber_telecomanda_schimb::{Exchange, PIECE_OUT, Store};

const PART: &str = "telecomanda.part";
/// The disk is written and read in blocks of this size, not at every piece of 3-4 KB.
const BLOCK: usize = 256 << 10;
/// Left free on the disk after a file that comes.
const SPARE: u64 = 16 << 20;

pub struct Swap {
    rows: Exchange,
    store: Folder,
}

impl Swap {
    pub fn new() -> Swap {
        let _ = fs::remove(&path(PART));
        Swap { rows: Exchange::new(), store: Folder::default() }
    }

    pub fn knows(word: &str) -> bool {
        Exchange::knows(word)
    }

    /// Does one row of the page; the answers go to `out`.
    pub fn row(&mut self, line: &str, out: &mut Vec<Vec<u8>>) -> Result<(), String> {
        // Refused before the first piece travels: what the OS would not keep at the end.
        if let ["pune", id, "fisier", _, name] = line.splitn(5, ' ').collect::<Vec<_>>()[..]
            && let Ok(id) = id.parse::<u32>()
            && is_secret(name)
        {
            out.push(format!("NUA {} numele arata a cheie (cheie, token, permite, parola)", id).into_bytes());
            return Ok(());
        }
        self.rows.row(line, &mut self.store, out).map_err(|_| String::from("rand gresit"))
    }

    /// Something waits to go to the page, which has room for it.
    pub fn ready(&self) -> bool {
        self.rows.ready()
    }

    /// The next message of a text or a file that goes to the page.
    pub fn next(&mut self) -> Option<Vec<u8>> {
        self.rows.next(&mut self.store)
    }

    /// The control stopped or the session ended: what was on its way is dropped, a file begun is deleted.
    pub fn release(&mut self) {
        self.rows.release(&mut self.store);
    }
}

impl Drop for Swap {
    fn drop(&mut self) {
        self.release();
    }
}

/// The one folder, and the block of the file on its way in each direction.
#[derive(Default)]
struct Folder {
    /// Bytes on the disk already, and the ones not written yet.
    written: u64,
    coming: Vec<u8>,
    /// The file that goes, and the block of it read last (from `at`).
    going: String,
    at: u64,
    block: Vec<u8>,
}

fn path(name: &str) -> String {
    format!("{}/{}", FILES_IN, name)
}

impl Folder {
    fn write_out(&mut self) -> bool {
        let done = fs::write(&path(PART), self.written, &self.coming).is_ok_and(|n| n == self.coming.len());
        self.written += self.coming.len() as u64;
        self.coming.clear();
        done
    }
}

impl Store for Folder {
    /// A longer text is refused by the library before it travels.
    fn clipboard_limit(&self) -> u32 {
        clip::MAX as u32
    }

    fn clipboard(&mut self) -> String {
        String::from_utf8_lossy(&clip::get()).into_owned()
    }

    fn set_clipboard(&mut self, text: String) {
        // Never too long: see `clipboard_limit`.
        let _ = clip::set(text.as_bytes());
    }

    /// The file systems here keep no time of a file: the order of the folder, the last put first.
    fn list(&mut self) -> Vec<(String, u64)> {
        let all = fs::list(FILES_IN).unwrap_or_default();
        let files = all.into_iter().rev().filter(|(n, k)| *k == Kind::File && n != PART && !is_secret(n));
        files.filter_map(|(n, _)| fs::size(&path(&n)).ok().map(|size| (n, size))).collect()
    }

    fn exists(&mut self, name: &str) -> bool {
        fs::kind(&path(name)).is_ok()
    }

    fn open(&mut self, name: &str) -> Option<u64> {
        let p = path(name);
        if is_secret(name) || fs::kind(&p) != Ok(Kind::File) {
            return None;
        }
        self.going = p;
        self.block.clear();
        fs::size(&self.going).ok()
    }

    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool {
        let at = u64::from(at);
        if at < self.at || at + buf.len() as u64 > self.at + self.block.len() as u64 {
            self.block.resize(BLOCK.max(PIECE_OUT), 0);
            let n = fs::read(&self.going, at, &mut self.block).unwrap_or(0);
            self.block.truncate(n);
            self.at = at;
        }
        let from = (at - self.at) as usize;
        let Some(bytes) = self.block.get(from..from + buf.len()) else { return false };
        buf.copy_from_slice(bytes);
        true
    }

    fn close(&mut self) {
        self.block = Vec::new();
    }

    fn create(&mut self, size: u32) -> bool {
        let part = path(PART);
        let room = fs::create_dirs(FILES_IN).is_ok()
            && fs::space(FILES_IN).is_ok_and(|s| s.is_none_or(|(_, free)| free >= u64::from(size) + SPARE));
        let _ = fs::remove(&part);
        (self.written, self.coming) = (0, vec![]);
        room && fs::create(&part, Kind::File).is_ok()
    }

    fn write(&mut self, bytes: &[u8]) -> bool {
        self.coming.extend_from_slice(bytes);
        self.coming.len() < BLOCK || self.write_out()
    }

    fn keep(&mut self, name: &str) -> bool {
        let done = (self.coming.is_empty() || self.write_out()) && !is_secret(name) && fs::rename(&path(PART), &path(name)).is_ok();
        if done {
            let _ = fs::flush(FILES_IN);
            crate::info!("telecomanda: fisier primit: {} ({} octeti)", path(name), self.written);
        }
        self.coming = Vec::new();
        done
    }

    fn discard(&mut self) {
        self.coming = Vec::new();
        let _ = fs::remove(&path(PART));
        crate::info!("telecomanda: fisierul inceput a fost sters");
    }
}
