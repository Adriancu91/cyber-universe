//! Copied text and files between the page and the OS (step T4), the OS's side. Their form: `telecomanda/PROTOCOL.md` §10.
//!
//! [`Exchange`] does the rows; what it needs from the OS (the clipboard, one folder) comes through [`Store`]. The page
//! asks and decides the pace; the OS only answers, so nothing is kept here but one piece at a time (and a text, at most
//! [`MAX_TEXT`]). A name that reaches the [`Store`] is always one plain name, never a path. A file begun is either kept
//! whole, with its sum checked, or discarded: also when the control or the session ends ([`Exchange::release`]).
//!
//! Whether a row may be done at all (`MOD control`) is asked before, by the session: nothing here gives control.
//!
//! `no_std` + `alloc`, no dependencies, no `unsafe`, no panic on any row.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// The longest copied text, in bytes.
pub const MAX_TEXT: u32 = 256 * 1024;
/// The largest file: the page holds it whole in the phone's memory.
pub const MAX_FILE: u32 = 64 * 1024 * 1024;
/// The longest name, in bytes.
pub const MAX_NAME: usize = 120;
/// Bytes in a `b` row (base64 makes 4 of 3); the longest such row has 4096 bytes with its end.
pub const PIECE_IN: usize = 3000;
/// Bytes in a `BUC ` message: with its heads it fills one record.
pub const PIECE_OUT: usize = 4080;
/// The most names in a `LIS `.
pub const MAX_LIST: usize = 500;

/// What the OS gives. The files are those of one folder, the remote control's own; every name is already checked.
/// At most one file is being written and at most one is being read at a time.
pub trait Store {
    fn clipboard(&mut self) -> String;
    fn set_clipboard(&mut self, text: String);
    /// The longest text its clipboard takes, in bytes. A longer one is refused before it is sent, never cut.
    fn clipboard_limit(&self) -> u32 {
        MAX_TEXT
    }
    /// The files of the folder, the newest first.
    fn list(&mut self) -> Vec<(String, u64)>;
    fn exists(&mut self, name: &str) -> bool;
    /// Opens a file for reading; its size.
    fn open(&mut self, name: &str) -> Option<u64>;
    /// Fills `buf` with the open file's bytes from `at` on.
    fn read(&mut self, at: u32, buf: &mut [u8]) -> bool;
    /// Done with the file opened for reading.
    fn close(&mut self);
    /// Begins a file of `size` bytes, under a name of the OS's choice that `list` does not show. `false` = no room.
    fn create(&mut self, size: u32) -> bool;
    /// Adds bytes at its end.
    fn write(&mut self, bytes: &[u8]) -> bool;
    /// It is whole: gives it its name. Never over another file (`name` did not exist a moment ago).
    fn keep(&mut self, name: &str) -> bool;
    /// It will not be whole: deletes it.
    fn discard(&mut self);
}

/// Why a row was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not a row of §10.
    Kind,
    /// A field is missing, is too much, or is not in its limits.
    Form,
}

/// Something coming from the page.
struct In {
    id: u32,
    /// `Some` = a text, gathered here; `None` = a file, in the [`Store`].
    text: Option<Vec<u8>>,
    name: String,
    size: u32,
    at: u32,
    sum: u64,
}

/// Something going to the page.
struct Out {
    id: u32,
    text: Option<String>,
    size: u32,
    at: u32,
    /// The page has room up to here.
    until: u32,
    sum: u64,
}

impl Out {
    fn ready(&self) -> bool {
        self.at < self.until || self.at == self.size
    }
}

/// In each direction at most one text and one file at a time: a copied word does not wait behind a large file.
#[derive(Default)]
pub struct Exchange {
    last: u32,
    coming: Vec<In>,
    going: Vec<Out>,
}

/// The sum of the bytes (FNV-1a, 64 bits, as for the screen): against mistakes, the records are already authenticated.
pub fn sum(start: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(start, |s, &b| (s ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}
/// The sum of nothing.
pub const SUM: u64 = 0xcbf2_9ce4_8422_2325;

/// One plain name, good on every file system the OS writes to.
pub fn good_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with(['.', ' '])
        && !name.ends_with(['.', ' '])
        && !name.contains(|c: char| c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

/// Text that may be in the clipboard: lines and tabs, no other control characters.
fn good_text(text: &str) -> bool {
    !text.contains(|c: char| c.is_control() && c != '\n' && c != '\t')
}

fn number(field: Option<&str>) -> Result<u32, Error> {
    // `+5` is a number for `parse`, not for the protocol.
    field.filter(|f| !f.starts_with('+')).and_then(|f| f.parse().ok()).ok_or(Error::Form)
}

fn no(id: u32, why: &str, out: &mut Vec<Vec<u8>>) {
    out.push(format!("NUA {id} {why}").into_bytes());
}

impl Exchange {
    pub fn new() -> Exchange {
        Exchange::default()
    }

    /// The number of the last thing begun, in either direction.
    pub fn last(&self) -> u32 {
        self.last
    }

    /// Is this row one of §10?
    pub fn knows(word: &str) -> bool {
        matches!(word, "lista" | "ia" | "pana" | "pune" | "b" | "capat" | "lasa")
    }

    /// Does one row (without its `\n`); the messages for the page are added to `out`. A piece, an end or a stop for
    /// something that is no longer going on is passed over: it was on its way when that ended.
    pub fn row(&mut self, line: &str, store: &mut impl Store, out: &mut Vec<Vec<u8>>) -> Result<(), Error> {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let mut f = rest.splitn(if word == "pune" { 4 } else { 3 }, ' ');
        match word {
            "lista" if rest.is_empty() => {
                let mut all = b"LIS ".to_vec();
                for (name, size) in store.list().into_iter().filter(|(n, _)| good_name(n)).take(MAX_LIST) {
                    all.extend_from_slice(format!("{size} {name}\n").as_bytes());
                }
                out.push(all);
            }
            "ia" => {
                let (id, what, name) = (number(f.next())?, f.next(), f.next());
                match (what, name) {
                    (Some("text"), None) => {}
                    (Some("fisier"), Some(_)) => {}
                    _ => return Err(Error::Form),
                }
                self.new_id(id)?;
                self.give(id, name, store, out);
            }
            "pune" => {
                let (id, what, size, name) = (number(f.next())?, f.next(), number(f.next())?, f.next());
                match (what, name) {
                    (Some("text"), None) => {}
                    (Some("fisier"), Some(_)) => {}
                    _ => return Err(Error::Form),
                }
                self.new_id(id)?;
                self.take(id, size, name, store, out);
            }
            "pana" => {
                let (id, until) = (number(f.next())?, number(f.next())?);
                if f.next().is_some() {
                    return Err(Error::Form);
                }
                if let Some(g) = self.going.iter_mut().find(|g| g.id == id) {
                    g.until = g.until.max(until.min(g.size));
                }
            }
            "b" => {
                let (id, at, data) = (number(f.next())?, number(f.next())?, f.next().ok_or(Error::Form)?);
                let bytes = from_base64(data).filter(|b| (1..=PIECE_IN).contains(&b.len())).ok_or(Error::Form)?;
                self.piece(id, at, &bytes, store, out);
            }
            "capat" => {
                let (id, sum) = (number(f.next())?, f.next().ok_or(Error::Form)?);
                if f.next().is_some() || sum.len() != 16 || !sum.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
                    return Err(Error::Form);
                }
                let sum = u64::from_str_radix(sum, 16).map_err(|_| Error::Form)?;
                self.whole(id, sum, store, out);
            }
            "lasa" => {
                let id = number(f.next())?;
                if f.next().is_some() {
                    return Err(Error::Form);
                }
                self.stop(Some(id), store);
            }
            _ => return Err(Error::Kind),
        }
        Ok(())
    }

    /// Lets go of everything: when the control stops and at the end of the session, however it ends.
    pub fn release(&mut self, store: &mut impl Store) {
        self.stop(None, store);
    }

    /// Is something waiting to go, with room at the page?
    pub fn ready(&self) -> bool {
        self.going.iter().any(Out::ready)
    }

    /// The next piece for the page, if it has room; of a text before that of a file. Call it between two frames, one piece at a time, so that the picture
    /// never waits behind a file.
    pub fn next(&mut self, store: &mut impl Store) -> Option<Vec<u8>> {
        let g = self.going.iter_mut().filter(|g| g.ready()).min_by_key(|g| g.text.is_none())?;
        if g.at < g.size {
            let n = PIECE_OUT.min((g.until - g.at) as usize);
            let mut m = Vec::with_capacity(12 + n);
            m.extend_from_slice(b"BUC ");
            m.extend_from_slice(&g.id.to_le_bytes());
            m.extend_from_slice(&g.at.to_le_bytes());
            m.resize(12 + n, 0);
            match &g.text {
                Some(t) => m[12..].copy_from_slice(&t.as_bytes()[g.at as usize..g.at as usize + n]),
                None if store.read(g.at, &mut m[12..]) => {}
                None => {
                    let id = g.id;
                    self.stop(Some(id), store);
                    return Some(format!("NUA {id} nu am putut citi fisierul").into_bytes());
                }
            }
            g.sum = sum(g.sum, &m[12..]);
            g.at += n as u32;
            return Some(m);
        }
        let m = format!("SUM {} {:016x}", g.id, g.sum).into_bytes();
        let id = g.id;
        self.stop(Some(id), store);
        Some(m)
    }

    fn new_id(&mut self, id: u32) -> Result<(), Error> {
        if id <= self.last {
            return Err(Error::Form);
        }
        self.last = id;
        Ok(())
    }

    fn stop(&mut self, id: Option<u32>, store: &mut impl Store) {
        let named = |i: u32| id.is_none_or(|id| id == i);
        if self.coming.iter().any(|c| named(c.id) && c.text.is_none()) {
            store.discard();
        }
        self.coming.retain(|c| !named(c.id));
        if self.going.iter().any(|g| named(g.id) && g.text.is_none()) {
            store.close();
        }
        self.going.retain(|g| !named(g.id));
    }

    /// `ia`: a text (no name) or a file.
    fn give(&mut self, id: u32, name: Option<&str>, store: &mut impl Store, out: &mut Vec<Vec<u8>>) {
        if self.going.iter().any(|g| g.text.is_some() == name.is_none()) {
            return no(id, "altceva e pe drum spre pagina", out);
        }
        let (text, size, limit) = match name {
            None => {
                let t = store.clipboard();
                let n = t.len() as u64;
                (Some(t), n, MAX_TEXT)
            }
            Some(name) if !good_name(name) => return no(id, "nume nepermis", out),
            Some(name) => match store.open(name) {
                Some(n) => (None, n, MAX_FILE),
                None => return no(id, "nu exista", out),
            },
        };
        if size > u64::from(limit) {
            if text.is_none() {
                store.close();
            }
            return no(id, &format!("prea mare, cel mult {limit}"), out);
        }
        out.push(format!("INC {id} {size}").into_bytes());
        self.going.push(Out { id, text, size: size as u32, at: 0, until: 0, sum: SUM });
    }

    /// `pune`: a text (no name) or a file.
    fn take(&mut self, id: u32, size: u32, name: Option<&str>, store: &mut impl Store, out: &mut Vec<Vec<u8>>) {
        if self.coming.iter().any(|c| c.text.is_some() == name.is_none()) {
            return no(id, "altceva e pe drum spre OS", out);
        }
        if name.is_some_and(|n| !good_name(n)) {
            return no(id, "nume nepermis", out);
        }
        let limit = if name.is_some() { MAX_FILE } else { store.clipboard_limit().min(MAX_TEXT) };
        if size > limit {
            return no(id, &format!("prea mare, cel mult {limit}"), out);
        }
        if name.is_some() && !store.create(size) {
            return no(id, "nu e loc pe disc", out);
        }
        let text = name.is_none().then(|| Vec::with_capacity(size as usize));
        self.coming.push(In { id, text, name: name.unwrap_or("").into(), size, at: 0, sum: SUM });
        out.push(format!("PRI {id} 0").into_bytes());
    }

    fn piece(&mut self, id: u32, at: u32, bytes: &[u8], store: &mut impl Store, out: &mut Vec<Vec<u8>>) {
        let Some(c) = self.coming.iter_mut().find(|c| c.id == id) else { return };
        let why = if at != c.at || bytes.len() > (c.size - c.at) as usize {
            "bucata nu e la locul ei"
        } else {
            let done = match &mut c.text {
                Some(t) => {
                    t.extend_from_slice(bytes);
                    true
                }
                None => store.write(bytes),
            };
            if done {
                c.at += bytes.len() as u32;
                c.sum = sum(c.sum, bytes);
                out.push(format!("PRI {id} {}", c.at).into_bytes());
                return;
            }
            "nu am putut scrie fisierul"
        };
        self.stop(Some(id), store);
        no(id, why, out);
    }

    fn whole(&mut self, id: u32, sum: u64, store: &mut impl Store, out: &mut Vec<Vec<u8>>) {
        let Some(i) = self.coming.iter().position(|c| c.id == id) else { return };
        let c = &mut self.coming[i];
        if c.at != c.size || c.sum != sum {
            self.stop(Some(id), store);
            return no(id, "nu a ajuns intreg", out);
        }
        if let Some(bytes) = c.text.take() {
            self.coming.remove(i);
            return match String::from_utf8(bytes).ok().filter(|t| good_text(t)) {
                Some(t) => {
                    store.set_clipboard(t);
                    out.push(format!("GTA {id}").into_bytes());
                }
                None => no(id, "nu e text", out),
            };
        }
        match free_name(&c.name, store).filter(|n| store.keep(n)) {
            Some(name) => {
                self.coming.remove(i);
                out.push(format!("GTA {id} {name}").into_bytes());
            }
            None => {
                self.stop(Some(id), store);
                no(id, "nu am putut pune fisierul in dosar", out);
            }
        }
    }
}

/// The name, or `name (2).ext`, `name (3).ext`… when it is taken.
fn free_name(name: &str, store: &mut impl Store) -> Option<String> {
    if !store.exists(name) {
        return Some(name.into());
    }
    let (stem, ext) = name.split_at(name.rfind('.').filter(|&i| i > 0 && name.len() - i <= 16).unwrap_or(name.len()));
    (2..1000).find_map(|n| {
        let mark = format!(" ({n})");
        let mut stem = stem;
        while stem.len() + mark.len() + ext.len() > MAX_NAME {
            stem = &stem[..stem.char_indices().next_back()?.0];
        }
        let new = format!("{stem}{mark}{ext}");
        (good_name(&new) && !store.exists(&new)).then_some(new)
    })
}

/// RFC 4648 section 4, with its padding; nothing else is accepted.
fn from_base64(s: &str) -> Option<Vec<u8>> {
    let s = s.as_bytes();
    if s.is_empty() || s.len() % 4 != 0 {
        return None;
    }
    let pad = s.iter().rev().take_while(|&&b| b == b'=').count();
    if pad > 2 {
        return None;
    }
    let mut out = vec![0; s.len() / 4 * 3];
    for (four, three) in s.chunks_exact(4).zip(out.chunks_exact_mut(3)) {
        let mut v = 0u32;
        for &b in four {
            v = v << 6
                | u32::from(match b {
                    b'A'..=b'Z' => b - b'A',
                    b'a'..=b'z' => b - b'a' + 26,
                    b'0'..=b'9' => b - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    b'=' => 0,
                    _ => return None,
                });
        }
        three.copy_from_slice(&v.to_be_bytes()[1..]);
    }
    // `=` only at the end, and the bits it cuts are zero.
    if s[..s.len() - pad].contains(&b'=') || out[out.len() - pad..].iter().any(|&b| b != 0) {
        return None;
    }
    out.truncate(out.len() - pad);
    Some(out)
}
