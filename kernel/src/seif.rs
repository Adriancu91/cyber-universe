//! The vault (P6-TUF-28, coada #26): one encrypted file, `seif.cus`, holding the secret files (tokens, keys), opened with
//! a password only Adrian knows. Format (docs/specs/SEIF.md):
//!   header (56 bytes): "CYBSEIF1" | version 1 (u32) | Argon2id m KiB, t, p (u32 each) | salt (16) | nonce (12)
//!   then the ChaCha20-Poly1305 encryption of the entries, with the header as associated data, then the 16-byte tag.
//!   Entries: name length (u16) | name (the secret's path, e.g. /usb/github.token) | value length (u32) | value.
//! The key is Argon2id(password, salt). It and the open entries live only here, in kernel memory; programs get a value
//! only by opening the secret's path after asking for it (`SYS_SECRET`, P6-23), the same rules as for the plain files.
//! Closing wipes the key and the values (overwritten with zeros). Every write uses a new random nonce.
//! Inspiration (ideas only): KeePassXC's KDBX (Argon2 + an AEAD over the whole database) and `pass`.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use cyber_crypto::argon2::{self, Block, Params};

use crate::fs::{self, FsError, Kind};
use crate::sched::Mutex;

const MAGIC: &[u8; 8] = b"CYBSEIF1";
const HEADER: usize = 56;
/// Where the vault is looked for, in this order.
pub const PLACES: [&str; 2] = ["/usb/seif.cus", "/disk/seif.cus"];
/// The parameters of a new vault: 64 MiB, 3 passes, 1 lane (about a second on TUF).
pub const DEFAULT: Params = Params { m: 64 * 1024, t: 3, p: 1 };
const MAX_FILE: usize = 1024 * 1024;

struct Open {
    path: String,
    key: [u8; 32],
    params: Params,
    salt: [u8; 16],
    entries: Vec<(String, Vec<u8>)>,
    /// Uptime (ms) of the last use: opening, or a secret read or put.
    last: u64,
}

impl Drop for Open {
    fn drop(&mut self) {
        wipe(&mut self.key);
        for (_, v) in self.entries.iter_mut() {
            wipe(v);
        }
    }
}

static VAULT: Mutex<Option<Open>> = Mutex::new(None);
/// Close by itself after this many ms without use (0 = never). Set by `seif` from the setting `seif_inchide_dupa`.
static IDLE_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    crate::arch::x86_64::apic::ticks() * 1000 / crate::arch::x86_64::apic::HZ
}

/// Closes the vault held in `g` when it has not been used for longer than the idle limit. Every entry point calls it
/// first, so no secret is served after the limit; the desktop asks for the status every 30 s, which wipes the memory
/// soon after the limit even when nothing asks for a secret.
fn expire(g: &mut Option<Open>) {
    let idle = IDLE_MS.load(Ordering::Relaxed);
    if idle > 0 && g.as_ref().is_some_and(|v| now_ms().saturating_sub(v.last) >= idle) {
        *g = None;
        crate::info!("seif: inchis singur dupa {} s fara folosire (cheia si valorile sterse din memorie)", idle / 1000);
    }
}

/// The idle limit in ms (0 = never).
pub fn set_idle_ms(ms: u64) {
    IDLE_MS.store(ms, Ordering::Relaxed);
}

pub fn idle_ms() -> u64 {
    IDLE_MS.load(Ordering::Relaxed)
}

/// Overwrites with zeros in a way the compiler keeps.
fn wipe(b: &mut [u8]) {
    for x in b.iter_mut() {
        // SAFETY: `x` is a valid, aligned, exclusive reference.
        unsafe { core::ptr::write_volatile(x, 0) };
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// No `seif.cus`.
    None,
    /// The file is not a vault, or it was changed: refused, nothing read.
    Damaged,
    /// The password does not open it (or the file was changed: Poly1305 cannot tell the two apart).
    WrongPassword,
    AlreadyExists,
    Closed,
    TooBig,
    Fs(FsError),
    /// P6-TUF-81: the guest mode never opens the vault.
    Guest,
}

impl Error {
    pub fn message(&self) -> &'static str {
        match self {
            Error::None => "nu exista niciun seif (seif.cus)",
            Error::Damaged => "seiful e stricat sau nu e un seif: refuzat, nimic citit",
            Error::WrongPassword => "parola nu deschide seiful (sau fisierul a fost schimbat): nimic citit",
            Error::AlreadyExists => "seiful exista deja",
            Error::Closed => "seiful e inchis",
            Error::TooBig => "seiful ar fi prea mare",
            Error::Fs(_) => "eroare de disc la seif",
            Error::Guest => "in modul musafir seiful nu se deschide",
        }
    }
}

/// Where the vault is. `save` writes `<place>.nou`, checks it, removes the old file, then renames: a stop between the
/// last two steps leaves only `<place>.nou`, which was already checked, so it is put back in its place here instead of
/// the vault looking lost (a `.nou` next to an existing vault is an unfinished write and is ignored, `save` removes it).
fn find() -> Option<&'static str> {
    for p in PLACES {
        if fs::kind(p) == Ok(Kind::File) {
            return Some(p);
        }
        let new = alloc::format!("{}.nou", p);
        if fs::kind(&new) == Ok(Kind::File) && fs::rename(&new, p).is_ok() {
            crate::warn!("seif: {} pus la loc din {} (scrierea de dinainte se oprise la redenumire)", p, new);
            return Some(p);
        }
    }
    None
}

fn derive(password: &[u8], salt: &[u8; 16], params: Params) -> Result<[u8; 32], Error> {
    let mut memory: Vec<Block> = Vec::new();
    memory.try_reserve_exact(argon2::blocks_needed(&params)).map_err(|_| Error::TooBig)?;
    memory.resize(argon2::blocks_needed(&params), [0; 128]);
    let mut key = [0u8; 32];
    let r = argon2::argon2id(&mut key, password, salt, &[], b"cyber-universe seif v1", params, &mut memory);
    // The Argon2 memory holds everything needed to recompute the key (its last blocks give it): wiped before it is freed.
    for b in memory.iter_mut() {
        for x in b.iter_mut() {
            // SAFETY: `x` is a valid, aligned, exclusive reference.
            unsafe { core::ptr::write_volatile(x, 0) };
        }
    }
    if r.is_err() {
        wipe(&mut key);
        return Err(Error::Damaged);
    }
    Ok(key)
}

fn header(params: Params, salt: &[u8; 16], nonce: &[u8; 12]) -> [u8; HEADER] {
    let mut h = [0u8; HEADER];
    h[..8].copy_from_slice(MAGIC);
    for (i, v) in [1, params.m, params.t, params.p].iter().enumerate() {
        h[8 + 4 * i..12 + 4 * i].copy_from_slice(&v.to_le_bytes());
    }
    h[24..40].copy_from_slice(salt);
    h[40..52].copy_from_slice(nonce);
    h
}

fn encode(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (n, v) in entries {
        out.extend_from_slice(&(n.len() as u16).to_le_bytes());
        out.extend_from_slice(n.as_bytes());
        out.extend_from_slice(&(v.len() as u32).to_le_bytes());
        out.extend_from_slice(v);
    }
    out
}

fn decode(mut d: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::new();
    while !d.is_empty() {
        let n = u16::from_le_bytes(d.get(..2)?.try_into().ok()?) as usize;
        let name = core::str::from_utf8(d.get(2..2 + n)?).ok()?.into();
        d = &d[2 + n..];
        let v = u32::from_le_bytes(d.get(..4)?.try_into().ok()?) as usize;
        out.push((name, d.get(4..4 + v)?.to_vec()));
        d = &d[4 + v..];
    }
    Some(out)
}

/// Writes the open vault to its file (new nonce), then reads it back and checks that it opens to the same entries.
fn save(v: &Open) -> Result<(), Error> {
    let mut nonce = [0u8; 12];
    crate::random::fill(&mut nonce);
    let h = header(v.params, &v.salt, &nonce);
    let mut body = encode(&v.entries);
    let tag = cyber_crypto::aead::seal(&v.key, &nonce, &h, &mut body);
    let mut file = Vec::with_capacity(HEADER + body.len() + 16);
    file.extend_from_slice(&h);
    file.extend_from_slice(&body);
    file.extend_from_slice(&tag);
    wipe(&mut body);
    if file.len() > MAX_FILE {
        return Err(Error::TooBig);
    }
    let new = alloc::format!("{}.nou", v.path);
    let _ = fs::remove(&new);
    fs::create(&new, Kind::File).map_err(Error::Fs)?;
    match fs::write(&new, 0, &file) {
        Ok(n) if n == file.len() => {}
        // P6-TUF-42: a full disk: no half-written copy is left behind; the old vault file was never touched.
        Ok(_) => {
            let _ = fs::remove(&new);
            return Err(Error::Fs(FsError::NoSpace));
        }
        Err(e) => {
            let _ = fs::remove(&new);
            return Err(Error::Fs(e));
        }
    }
    let back = fs::read_all(&new).map_err(Error::Fs)?;
    let (_, mut entries) = unseal(&back, &v.key)?;
    let same = entries == v.entries;
    for (_, e) in entries.iter_mut() {
        wipe(e);
    }
    if !same {
        let _ = fs::remove(&new);
        return Err(Error::Damaged);
    }
    match fs::remove(&v.path) {
        Ok(()) | Err(FsError::NotFound) => {}
        Err(e) => return Err(Error::Fs(e)),
    }
    fs::rename(&new, &v.path).map_err(Error::Fs)?;
    Ok(())
}

/// The header fields of a vault file.
fn parse_header(file: &[u8]) -> Result<(Params, [u8; 16]), Error> {
    if file.len() < HEADER + 16 || &file[..8] != MAGIC || file[8..12] != 1u32.to_le_bytes() {
        return Err(Error::Damaged);
    }
    let w = |i: usize| u32::from_le_bytes(file[8 + 4 * i..12 + 4 * i].try_into().unwrap());
    let params = Params { m: w(1), t: w(2), p: w(3) };
    // Bounds: no file may make the kernel take more than 1 GiB or run for hours.
    if params.p == 0 || params.p > 8 || params.t == 0 || params.t > 10 || params.m < 8 * params.p || params.m > 1024 * 1024 {
        return Err(Error::Damaged);
    }
    Ok((params, file[24..40].try_into().unwrap()))
}

fn unseal(file: &[u8], key: &[u8; 32]) -> Result<(Params, Vec<(String, Vec<u8>)>), Error> {
    let (params, _) = parse_header(file)?;
    let nonce: [u8; 12] = file[40..52].try_into().unwrap();
    let mut body = file[HEADER..file.len() - 16].to_vec();
    if !cyber_crypto::aead::open(key, &nonce, &file[..HEADER], &mut body, &file[file.len() - 16..]) {
        return Err(Error::WrongPassword);
    }
    let entries = decode(&body).ok_or(Error::Damaged);
    wipe(&mut body);
    Ok((params, entries?))
}

/// 0 = no vault, 1 = closed, 2 = open.
pub fn status() -> u8 {
    let mut g = VAULT.lock();
    expire(&mut g);
    if g.is_some() {
        2
    } else if find().is_some() {
        1
    } else {
        0
    }
}

/// Makes a new, empty vault at `path` (one of `PLACES`) and leaves it open.
pub fn create(path: &str, password: &[u8], params: Params) -> Result<(), Error> {
    if find().is_some() {
        return Err(Error::AlreadyExists);
    }
    let mut salt = [0u8; 16];
    crate::random::fill(&mut salt);
    let key = derive(password, &salt, params)?;
    let v = Open { path: path.into(), key, params, salt, entries: Vec::new(), last: now_ms() };
    save(&v)?;
    crate::info!("seif: creat {} (Argon2id {} KiB, {} treceri)", path, params.m, params.t);
    *VAULT.lock() = Some(v);
    Ok(())
}

pub fn open(password: &[u8]) -> Result<usize, Error> {
    if crate::acasa::guest() {
        return Err(Error::Guest);
    }
    let path = find().ok_or(Error::None)?;
    let file = fs::read_all(path).map_err(Error::Fs)?;
    let (params, salt) = parse_header(&file)?;
    let mut key = derive(password, &salt, params)?;
    let (_, entries) = match unseal(&file, &key) {
        Ok(x) => x,
        Err(e) => {
            wipe(&mut key);
            crate::warn!("seif: {}", e.message());
            return Err(e);
        }
    };
    let n = entries.len();
    crate::info!("seif: deschis ({} intrari)", n);
    *VAULT.lock() = Some(Open { path: path.into(), key, params, salt, entries, last: now_ms() });
    Ok(n)
}

/// Wipes the key and the values from memory.
pub fn close() {
    if VAULT.lock().take().is_some() {
        crate::info!("seif: inchis (cheia si valorile sterse din memorie)");
    }
}

/// Whether the closed vault's memory is all gone (the test of `close`).
pub fn is_closed() -> bool {
    VAULT.lock().is_none()
}

/// Puts (or replaces) one secret; the vault is written and checked before this returns.
pub fn put(name: &str, value: &[u8]) -> Result<(), Error> {
    let mut g = VAULT.lock();
    expire(&mut g);
    let v = g.as_mut().ok_or(Error::Closed)?;
    v.last = now_ms();
    // P6-TUF-42: a put that cannot be saved (a full disk) leaves the vault as it was, in memory too.
    let old = match v.entries.iter_mut().find(|(n, _)| n == name) {
        Some(e) => Some(core::mem::replace(&mut e.1, value.to_vec())),
        None => {
            v.entries.push((name.into(), value.to_vec()));
            None
        }
    };
    if let Err(e) = save(v) {
        match old {
            Some(prev) => {
                if let Some(x) = v.entries.iter_mut().find(|(n, _)| n == name) {
                    wipe(&mut x.1);
                    x.1 = prev;
                }
            }
            None => {
                if let Some(mut x) = v.entries.pop() {
                    wipe(&mut x.1);
                }
            }
        }
        return Err(e);
    }
    if let Some(mut prev) = old {
        wipe(&mut prev);
    }
    crate::info!("seif: {} pus in seif", name);
    Ok(())
}

pub fn remove(name: &str) -> Result<bool, Error> {
    let mut g = VAULT.lock();
    expire(&mut g);
    let v = g.as_mut().ok_or(Error::Closed)?;
    let before = v.entries.len();
    v.entries.retain_mut(|(n, val)| {
        let keep = n != name;
        if !keep {
            wipe(val);
        }
        keep
    });
    let gone = v.entries.len() != before;
    if gone {
        save(v)?;
    }
    Ok(gone)
}

/// The names in the open vault (never the values).
pub fn names() -> Result<Vec<String>, Error> {
    let mut g = VAULT.lock();
    expire(&mut g);
    Ok(g.as_ref().ok_or(Error::Closed)?.entries.iter().map(|(n, _)| n.clone()).collect())
}

/// The value of the secret at the canonical `path`, while the vault is open.
pub fn get(path: &str) -> Option<Vec<u8>> {
    let mut g = VAULT.lock();
    expire(&mut g);
    let v = g.as_mut()?;
    let found = v.entries.iter().find(|(n, _)| crate::proc::rights::canonical(n).as_deref() == Some(path)).map(|(_, v)| v.clone());
    if found.is_some() {
        v.last = now_ms();
    }
    found
}

/// A new password: new salt, new key, the same entries.
pub fn change_password(new: &[u8]) -> Result<(), Error> {
    let mut g = VAULT.lock();
    expire(&mut g);
    let v = g.as_mut().ok_or(Error::Closed)?;
    let mut salt = [0u8; 16];
    crate::random::fill(&mut salt);
    let key = derive(new, &salt, v.params)?;
    let (mut old_key, old_salt) = (v.key, v.salt);
    v.key = key;
    v.salt = salt;
    if let Err(e) = save(v) {
        v.key = old_key;
        v.salt = old_salt;
        wipe(&mut old_key);
        return Err(e);
    }
    wipe(&mut old_key);
    crate::info!("seif: parola schimbata");
    Ok(())
}
