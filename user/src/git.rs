//! Git repositories, local part (P6-TUF-62 steps 1–3, coada #60 of the TUF lab): read the objects (loose and in packs,
//! with OFS / REF deltas), the refs (loose and `packed-refs`), the index (v2 / v3), then `status`, `diff`, `add` and
//! `commit` written so that the usual `git` on TUF or Windows accepts the repository (`git fsck`, a clean `git status`).
//! The file system comes in through the `Fs` trait (the OS's calls in `bin/git.rs`, std in the native test).
//! Written from the public descriptions of the formats only (gitformat-index, gitformat-pack, gitrepository-layout,
//! gitignore) and the behaviour of `git` on TUF; Git's own source (GPL) is not read. Included with `#[path]`; needs
//! `crate::sha1`, `crate::png` (zlib) and `crate::diff` at the crate root. Our own code.

use crate::diff;
use crate::png;
use crate::sha1::sha1;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// The biggest object (and pack) read, as in the plan's v1 limits.
pub const MAX_OBJECT: usize = 64 * 1024 * 1024;
const MAX_DEPTH: u32 = 128;

/// What `Repo` needs from the file system. Paths are absolute, with '/'.
pub trait Fs {
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    /// Creates or replaces the file (a failed write must not leave half a file under `path`).
    fn write(&mut self, path: &str, data: &[u8]) -> Result<(), String>;
    /// The names in a folder with `true` for sub-folders; `None` if `dir` is not a folder.
    fn list(&self, dir: &str) -> Option<Vec<(String, bool)>>;
    /// Creates the folder; fine if it is already there.
    fn mkdir(&mut self, path: &str) -> Result<(), String>;
    /// Removes a file (checkout / pull, when a commit no longer has it).
    fn remove(&mut self, path: &str) -> Result<(), String>;
}

// ---------------------------------------------------------------- ids and objects

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Id(pub [u8; 20]);

const HEX: &[u8; 16] = b"0123456789abcdef";

impl Id {
    pub fn hex(&self) -> String {
        let mut s = String::with_capacity(40);
        for b in self.0 {
            s.push(HEX[(b >> 4) as usize] as char);
            s.push(HEX[(b & 15) as usize] as char);
        }
        s
    }
    pub fn short(&self) -> String {
        let mut h = self.hex();
        h.truncate(7);
        h
    }
    pub fn parse(s: &str) -> Option<Id> {
        let b = s.as_bytes();
        if b.len() != 40 {
            return None;
        }
        let mut out = [0u8; 20];
        for i in 0..20 {
            out[i] = (nibble(b[2 * i])? << 4) | nibble(b[2 * i + 1])?;
        }
        Some(Id(out))
    }
    fn from_slice(b: &[u8]) -> Option<Id> {
        b.get(..20).map(|s| {
            let mut out = [0u8; 20];
            out.copy_from_slice(s);
            Id(out)
        })
    }
}

fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Commit,
    Tree,
    Blob,
    Tag,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Commit => "commit",
            Kind::Tree => "tree",
            Kind::Blob => "blob",
            Kind::Tag => "tag",
        }
    }
    fn from_name(s: &[u8]) -> Option<Kind> {
        match s {
            b"commit" => Some(Kind::Commit),
            b"tree" => Some(Kind::Tree),
            b"blob" => Some(Kind::Blob),
            b"tag" => Some(Kind::Tag),
            _ => None,
        }
    }
    fn from_pack(t: u8) -> Option<Kind> {
        match t {
            1 => Some(Kind::Commit),
            2 => Some(Kind::Tree),
            3 => Some(Kind::Blob),
            4 => Some(Kind::Tag),
            _ => None,
        }
    }
}

/// The text Git hashes and stores for an object: "<kind> <size>\0" and the data.
fn framed(kind: Kind, data: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(data.len() + 32);
    v.extend_from_slice(kind.name().as_bytes());
    v.push(b' ');
    v.extend_from_slice(data.len().to_string().as_bytes());
    v.push(0);
    v.extend_from_slice(data);
    v
}

pub fn object_id(kind: Kind, data: &[u8]) -> Id {
    Id(sha1(&framed(kind, data)))
}

/// zlib (RFC 1950) around our fixed-code DEFLATE (`arhiva.rs`); Git reads any valid zlib.
pub fn zlib_pack(data: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(data.len() / 2 + 16);
    v.extend_from_slice(&[0x78, 0x01]);
    v.extend_from_slice(&crate::arhiva::deflate(data));
    v.extend_from_slice(&png::adler32(data).to_be_bytes());
    v
}

/// Applies a Git delta (gitformat-pack, "Deltified representation") to `base`.
pub fn apply_delta(base: &[u8], delta: &[u8]) -> Result<Vec<u8>, String> {
    let mut i = 0;
    let src = delta_size(delta, &mut i)?;
    let dst = delta_size(delta, &mut i)?;
    if src != base.len() || dst > MAX_OBJECT {
        return Err("delta pentru alta baza".into());
    }
    let mut out = Vec::with_capacity(dst);
    let at = |i: usize| delta.get(i).copied().ok_or_else(|| String::from("delta taiata"));
    while i < delta.len() {
        let op = delta[i];
        i += 1;
        if op & 0x80 != 0 {
            let (mut off, mut size) = (0usize, 0usize);
            for k in 0..4 {
                if op & (1 << k) != 0 {
                    off |= (at(i)? as usize) << (8 * k);
                    i += 1;
                }
            }
            for k in 0..3 {
                if op & (0x10 << k) != 0 {
                    size |= (at(i)? as usize) << (8 * k);
                    i += 1;
                }
            }
            if size == 0 {
                size = 0x10000;
            }
            let piece = base.get(off..off + size).ok_or("delta copiaza din afara bazei")?;
            out.extend_from_slice(piece);
        } else if op != 0 {
            let piece = delta.get(i..i + op as usize).ok_or("delta taiata")?;
            out.extend_from_slice(piece);
            i += op as usize;
        } else {
            return Err("delta cu instructiunea 0".into());
        }
    }
    if out.len() != dst {
        return Err("delta da alta marime".into());
    }
    Ok(out)
}

fn delta_size(d: &[u8], i: &mut usize) -> Result<usize, String> {
    let (mut v, mut shift) = (0usize, 0);
    loop {
        let c = *d.get(*i).ok_or("delta taiata")?;
        *i += 1;
        if shift > 56 {
            return Err("delta cu marime prea mare".into());
        }
        v |= ((c & 0x7f) as usize) << shift;
        shift += 7;
        if c & 0x80 == 0 {
            return Ok(v);
        }
    }
}

// ---------------------------------------------------------------- commits and trees

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    /// "Name <email>"
    pub who: String,
    pub time: i64,
    /// "+0200"
    pub tz: String,
}

#[derive(Clone, Debug)]
pub struct Commit {
    pub tree: Id,
    pub parents: Vec<Id>,
    pub author: Person,
    pub committer: Person,
    pub message: String,
}

fn parse_person(s: &str) -> Person {
    // "Name <email> 1700000000 +0200"
    let mut it = s.rsplitn(3, ' ');
    let tz = it.next().unwrap_or("").to_string();
    let time = it.next().and_then(|t| t.parse().ok()).unwrap_or(0);
    let who = it.next().unwrap_or("").to_string();
    Person { who, time, tz }
}

pub fn parse_commit(data: &[u8]) -> Result<Commit, String> {
    let text = String::from_utf8_lossy(data);
    let (head, message) = text.split_once("\n\n").unwrap_or((&text, ""));
    let (mut tree, mut parents, mut author, mut committer) = (None, Vec::new(), None, None);
    for line in head.lines() {
        if line.starts_with(' ') {
            continue; // the continuation of a header (a signature)
        }
        let (k, v) = line.split_once(' ').unwrap_or((line, ""));
        match k {
            "tree" => tree = Id::parse(v),
            "parent" => parents.push(Id::parse(v).ok_or("parinte stricat")?),
            "author" => author = Some(parse_person(v)),
            "committer" => committer = Some(parse_person(v)),
            _ => {}
        }
    }
    let tree = tree.ok_or("commit fara arbore")?;
    let author = author.ok_or("commit fara autor")?;
    let committer = committer.unwrap_or_else(|| author.clone());
    Ok(Commit { tree, parents, author, committer, message: message.to_string() })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeEntry {
    pub mode: u32,
    pub name: String,
    pub id: Id,
}

pub const MODE_DIR: u32 = 0o40000;
pub const MODE_FILE: u32 = 0o100644;
pub const MODE_LINK: u32 = 0o120000;
pub const MODE_GITLINK: u32 = 0o160000;

pub fn parse_tree(data: &[u8]) -> Result<Vec<TreeEntry>, String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let sp = data[i..].iter().position(|&b| b == b' ').ok_or("arbore stricat")? + i;
        let nul = data[sp..].iter().position(|&b| b == 0).ok_or("arbore stricat")? + sp;
        let mode = core::str::from_utf8(&data[i..sp]).ok().and_then(|m| u32::from_str_radix(m, 8).ok()).ok_or("mod stricat")?;
        let name = String::from_utf8_lossy(&data[sp + 1..nul]).into_owned();
        let id = Id::from_slice(&data[nul + 1..]).ok_or("arbore taiat")?;
        out.push(TreeEntry { mode, name, id });
        i = nul + 21;
    }
    Ok(out)
}

/// Tree order: by name, a folder compared as if its name ended in '/'.
fn tree_key(name: &str, mode: u32) -> Vec<u8> {
    let mut k = name.as_bytes().to_vec();
    if mode == MODE_DIR {
        k.push(b'/');
    }
    k
}

pub fn tree_bytes(entries: &[TreeEntry]) -> Vec<u8> {
    let mut sorted: Vec<&TreeEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| tree_key(&a.name, a.mode).cmp(&tree_key(&b.name, b.mode)));
    let mut v = Vec::new();
    for e in sorted {
        v.extend_from_slice(format!("{:o} {}", e.mode, e.name).as_bytes());
        v.push(0);
        v.extend_from_slice(&e.id.0);
    }
    v
}

// ---------------------------------------------------------------- the index

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// ctime s, ns, mtime s, ns, dev, ino, uid, gid: kept as read; zero for entries written here (Git then compares the
    /// content once and refreshes them).
    pub stat: [u32; 8],
    pub mode: u32,
    pub size: u32,
    pub id: Id,
    /// Bits 12–13: the stage (non-zero only during a merge conflict).
    pub flags: u16,
    pub path: String,
}

impl Entry {
    pub fn stage(&self) -> u16 {
        (self.flags >> 12) & 3
    }
    fn new(path: &str, mode: u32, size: usize, id: Id) -> Entry {
        Entry { stat: [0; 8], mode, size: size as u32, id, flags: (path.len().min(0xFFF)) as u16, path: path.to_string() }
    }
}

fn be32(d: &[u8], i: usize) -> Result<u32, String> {
    d.get(i..i + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| "index taiat".into())
}

/// Reads an index file (gitformat-index, versions 2 and 3).
pub fn parse_index(d: &[u8]) -> Result<Vec<Entry>, String> {
    if d.len() < 32 || &d[..4] != b"DIRC" {
        return Err("index stricat (lipseste DIRC)".into());
    }
    if sha1(&d[..d.len() - 20]) != d[d.len() - 20..] {
        return Err("index stricat (suma SHA-1 gresita)".into());
    }
    let version = be32(d, 4)?;
    if version != 2 && version != 3 {
        return Err(format!("index versiunea {} (stiu doar 2 si 3)", version));
    }
    let count = be32(d, 8)? as usize;
    let mut out = Vec::with_capacity(count);
    let mut i = 12;
    for _ in 0..count {
        let start = i;
        let mut stat = [0u32; 8];
        let raw: [u32; 10] = core::array::from_fn(|k| be32(d, i + 4 * k).unwrap_or(0));
        stat[..6].copy_from_slice(&raw[..6]);
        let mode = raw[6];
        stat[6] = raw[7];
        stat[7] = raw[8];
        let size = raw[9];
        i += 40;
        let id = Id::from_slice(d.get(i..).ok_or("index taiat")?).ok_or("index taiat")?;
        i += 20;
        let flags = d.get(i..i + 2).map(|b| u16::from_be_bytes([b[0], b[1]])).ok_or("index taiat")?;
        i += 2;
        if flags & 0x4000 != 0 {
            if version < 3 {
                return Err("index v2 cu marcaje extinse".into());
            }
            let ext = d.get(i..i + 2).map(|b| u16::from_be_bytes([b[0], b[1]])).ok_or("index taiat")?;
            if ext != 0 {
                return Err("index cu marcaje extinse (skip-worktree / intent-to-add): nu le stiu inca".into());
            }
            i += 2;
        }
        let nul = d[i..].iter().position(|&b| b == 0).ok_or("index taiat")? + i;
        let path = String::from_utf8_lossy(&d[i..nul]).into_owned();
        // The entry is padded with 1–8 NUL bytes to a multiple of 8.
        let len = nul - start;
        i = start + ((len + 8) & !7);
        out.push(Entry { stat, mode, size, id, flags: flags & !0x4000, path });
    }
    Ok(out)
}

/// The bytes of an index v2 with `entries` (sorted by path, then stage), no extensions.
pub fn index_bytes(entries: &[Entry]) -> Vec<u8> {
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()).then(a.stage().cmp(&b.stage())));
    let mut v = Vec::new();
    v.extend_from_slice(b"DIRC");
    v.extend_from_slice(&2u32.to_be_bytes());
    v.extend_from_slice(&(sorted.len() as u32).to_be_bytes());
    for e in sorted {
        let start = v.len();
        for (k, s) in e.stat.iter().enumerate() {
            if k == 6 {
                v.extend_from_slice(&e.mode.to_be_bytes());
            }
            v.extend_from_slice(&s.to_be_bytes());
        }
        v.extend_from_slice(&e.size.to_be_bytes());
        v.extend_from_slice(&e.id.0);
        let flags = (e.flags & 0x3000) | (e.path.len().min(0xFFF) as u16);
        v.extend_from_slice(&flags.to_be_bytes());
        v.extend_from_slice(e.path.as_bytes());
        let len = v.len() - start;
        let padded = (len + 8) & !7;
        v.resize(start + padded, 0);
    }
    let sum = sha1(&v);
    v.extend_from_slice(&sum);
    v
}

// ---------------------------------------------------------------- .gitignore

struct Rule {
    base: String,
    pattern: String,
    negate: bool,
    dir_only: bool,
    anchored: bool,
}

#[derive(Default)]
struct Ignore {
    rules: Vec<Rule>,
}

impl Ignore {
    fn add(&mut self, base: &str, text: &str) {
        for line in text.lines() {
            let mut p = line.trim_end_matches('\r');
            // Trailing spaces are dropped unless escaped.
            while p.ends_with(' ') && !p.ends_with("\\ ") {
                p = &p[..p.len() - 1];
            }
            if p.is_empty() || p.starts_with('#') {
                continue;
            }
            let negate = p.starts_with('!');
            if negate {
                p = &p[1..];
            }
            let dir_only = p.ends_with('/');
            let p = p.trim_end_matches('/');
            let anchored = p.contains('/');
            let p = p.trim_start_matches('/');
            if p.is_empty() {
                continue;
            }
            self.rules.push(Rule { base: base.to_string(), pattern: p.to_string(), negate, dir_only, anchored });
        }
    }

    /// Whether `path` (relative to the work tree) is ignored: the last rule that matches decides.
    fn ignored(&self, path: &str, is_dir: bool) -> bool {
        let mut out = false;
        for r in &self.rules {
            let rel = if r.base.is_empty() {
                path
            } else {
                match path.strip_prefix(r.base.as_str()).and_then(|x| x.strip_prefix('/')) {
                    Some(x) => x,
                    None => continue,
                }
            };
            if r.dir_only && !is_dir {
                continue;
            }
            let hit = if r.anchored { glob(r.pattern.as_bytes(), rel.as_bytes()) } else { glob(r.pattern.as_bytes(), rel.rsplit('/').next().unwrap_or(rel).as_bytes()) };
            if hit {
                out = !r.negate;
            }
        }
        out
    }
}

/// gitignore globs: `*` and `?` stop at '/', `**` crosses it, `[...]` classes, `\` escapes.
fn glob(p: &[u8], s: &[u8]) -> bool {
    if p.is_empty() {
        return s.is_empty();
    }
    if p.starts_with(b"**") {
        let rest = &p[2..];
        if let Some(r) = rest.strip_prefix(b"/") {
            // "**/" = no folder or any folders in front.
            return glob(r, s) || (0..s.len()).any(|k| s[k] == b'/' && glob(r, &s[k + 1..]));
        }
        return (0..=s.len()).any(|k| glob(rest, &s[k..]));
    }
    match p[0] {
        b'*' => (0..=s.len()).take_while(|&k| k == 0 || s[k - 1] != b'/').any(|k| glob(&p[1..], &s[k..])),
        b'?' => !s.is_empty() && s[0] != b'/' && glob(&p[1..], &s[1..]),
        b'[' => {
            let Some(end) = p[1..].iter().position(|&c| c == b']').map(|e| e + 1) else {
                return !s.is_empty() && s[0] == b'[' && glob(&p[1..], &s[1..]);
            };
            if s.is_empty() || s[0] == b'/' {
                return false;
            }
            let mut class = &p[1..end];
            let not = class.first().is_some_and(|&c| c == b'!' || c == b'^');
            if not {
                class = &class[1..];
            }
            let mut hit = false;
            let mut k = 0;
            while k < class.len() {
                if k + 2 < class.len() && class[k + 1] == b'-' {
                    hit |= class[k] <= s[0] && s[0] <= class[k + 2];
                    k += 3;
                } else {
                    hit |= class[k] == s[0];
                    k += 1;
                }
            }
            hit != not && glob(&p[end + 1..], &s[1..])
        }
        b'\\' if p.len() > 1 => !s.is_empty() && s[0] == p[1] && glob(&p[2..], &s[1..]),
        c => !s.is_empty() && s[0] == c && glob(&p[1..], &s[1..]),
    }
}

// ---------------------------------------------------------------- the repository

struct Pack {
    data: Vec<u8>,
    /// (id, offset), sorted by id (as in the .idx).
    index: Vec<(Id, usize)>,
}

pub enum Head {
    /// On a branch ("refs/heads/main"), with its commit if it has one yet.
    Branch(String, Option<Id>),
    Detached(Id),
}

pub struct Repo<F: Fs> {
    pub fs: F,
    /// The work tree, without a trailing '/'.
    pub work: String,
    pub git: String,
    packs: Vec<Pack>,
}

fn join(a: &str, b: &str) -> String {
    if b.is_empty() {
        a.to_string()
    } else if a.ends_with('/') {
        format!("{}{}", a, b)
    } else {
        format!("{}/{}", a, b)
    }
}

impl<F: Fs> Repo<F> {
    /// Opens the repository whose work tree is `work` (it holds `.git/`).
    pub fn open(fs: F, work: &str) -> Result<Repo<F>, String> {
        let work = work.trim_end_matches('/');
        let work = if work.is_empty() { "/" } else { work };
        let git = join(work, ".git");
        if fs.read(&join(&git, "HEAD")).is_none() {
            return Err(format!("{}: nu e un depozit Git (lipseste .git/HEAD)", work));
        }
        if let Some(cfg) = fs.read(&join(&git, "config")) {
            let cfg = String::from_utf8_lossy(&cfg).to_ascii_lowercase();
            if cfg.lines().any(|l| l.trim().replace(' ', "") == "objectformat=sha256") {
                return Err("depozit SHA-256: v1 stie doar SHA-1".into());
            }
        }
        let mut repo = Repo { fs, work: work.to_string(), git, packs: Vec::new() };
        repo.load_packs()?;
        Ok(repo)
    }

    /// Makes an empty repository in `work` (branch `main`), like `git init`.
    pub fn init(mut fs: F, work: &str) -> Result<Repo<F>, String> {
        let work = work.trim_end_matches('/');
        let git = join(work, ".git");
        if fs.read(&join(&git, "HEAD")).is_some() {
            return Err(format!("{}: e deja un depozit Git", work));
        }
        fs.mkdir(work)?;
        for d in ["", "objects", "objects/info", "objects/pack", "refs", "refs/heads", "refs/tags"] {
            fs.mkdir(&join(&git, d))?;
        }
        fs.write(&join(&git, "HEAD"), b"ref: refs/heads/main\n")?;
        fs.write(&join(&git, "config"), b"[core]\n\trepositoryformatversion = 0\n\tfilemode = false\n\tbare = false\n")?;
        Repo::open(fs, work)
    }

    fn load_packs(&mut self) -> Result<(), String> {
        let dir = join(&self.git, "objects/pack");
        let Some(names) = self.fs.list(&dir) else { return Ok(()) };
        for (name, is_dir) in names {
            if is_dir || !name.ends_with(".idx") {
                continue;
            }
            let idx = self.fs.read(&join(&dir, &name)).ok_or_else(|| format!("nu pot citi {}", name))?;
            let pack_name = format!("{}.pack", &name[..name.len() - 4]);
            let data = self.fs.read(&join(&dir, &pack_name)).ok_or_else(|| format!("lipseste {}", pack_name))?;
            let index = parse_idx(&idx).map_err(|e| format!("{}: {}", name, e))?;
            if data.len() < 32 || &data[..4] != b"PACK" {
                return Err(format!("{}: nu e un pachet Git", pack_name));
            }
            if data[data.len() - 20..] != idx[idx.len() - 40..idx.len() - 20] {
                return Err(format!("{}: nu se potriveste cu {}", pack_name, name));
            }
            self.packs.push(Pack { data, index });
        }
        Ok(())
    }

    fn loose_path(&self, id: &Id) -> String {
        let h = id.hex();
        format!("{}/objects/{}/{}", self.git, &h[..2], &h[2..])
    }

    /// The object `id`: its kind and data.
    pub fn read(&self, id: &Id) -> Result<(Kind, Vec<u8>), String> {
        self.read_depth(id, 0)
    }

    fn read_depth(&self, id: &Id, depth: u32) -> Result<(Kind, Vec<u8>), String> {
        if let Some(z) = self.fs.read(&self.loose_path(id)) {
            let raw = png::zlib(&z, MAX_OBJECT + 64).map_err(|e| format!("{}: {}", id.hex(), e))?;
            let nul = raw.iter().position(|&b| b == 0).ok_or("obiect fara antet")?;
            let (kind, size) = raw[..nul].split(|&b| b == b' ').fold((None, None), |acc, part| match acc {
                (None, _) => (Some(part), None),
                (k, None) => (k, Some(part)),
                x => x,
            });
            let kind = kind.and_then(Kind::from_name).ok_or("tip de obiect necunoscut")?;
            let size: usize = size.and_then(|s| core::str::from_utf8(s).ok()?.parse().ok()).ok_or("marime stricata")?;
            if size != raw.len() - nul - 1 {
                return Err(format!("{}: marime gresita", id.hex()));
            }
            return Ok((kind, raw[nul + 1..].to_vec()));
        }
        for (p, pack) in self.packs.iter().enumerate() {
            if let Ok(k) = pack.index.binary_search_by(|(x, _)| x.cmp(id)) {
                return self.pack_entry(p, pack.index[k].1, depth);
            }
        }
        Err(format!("obiectul {} lipseste", id.hex()))
    }

    fn pack_entry(&self, p: usize, off: usize, depth: u32) -> Result<(Kind, Vec<u8>), String> {
        if depth > MAX_DEPTH {
            return Err("lant de delte prea lung".into());
        }
        let d = &self.packs[p].data;
        let at = |i: usize| d.get(i).copied().ok_or_else(|| String::from("pachet taiat"));
        let mut i = off;
        let mut c = at(i)?;
        i += 1;
        let t = (c >> 4) & 7;
        let (mut size, mut shift) = ((c & 15) as usize, 4);
        while c & 0x80 != 0 {
            c = at(i)?;
            i += 1;
            if shift > 56 {
                return Err("marime stricata in pachet".into());
            }
            size |= ((c & 0x7f) as usize) << shift;
            shift += 7;
        }
        if size > MAX_OBJECT {
            return Err("obiect prea mare (peste 64 MiB)".into());
        }
        match t {
            1..=4 => {
                let (out, _) = png::zlib_counted(&d[i..], size).map_err(String::from)?;
                if out.len() != size {
                    return Err("obiect din pachet cu alta marime".into());
                }
                Ok((Kind::from_pack(t).unwrap_or(Kind::Blob), out))
            }
            6 => {
                c = at(i)?;
                i += 1;
                let mut back = (c & 0x7f) as usize;
                while c & 0x80 != 0 {
                    c = at(i)?;
                    i += 1;
                    back = ((back + 1) << 7) | (c & 0x7f) as usize;
                }
                let base_off = off.checked_sub(back).filter(|&b| b >= 12).ok_or("delta spre o baza din afara pachetului")?;
                let (kind, base) = self.pack_entry(p, base_off, depth + 1)?;
                let (delta, _) = png::zlib_counted(&d[i..], size).map_err(String::from)?;
                Ok((kind, apply_delta(&base, &delta)?))
            }
            7 => {
                let base_id = Id::from_slice(d.get(i..).ok_or("pachet taiat")?).ok_or("pachet taiat")?;
                i += 20;
                let (kind, base) = self.read_depth(&base_id, depth + 1)?;
                let (delta, _) = png::zlib_counted(&d[i..], size).map_err(String::from)?;
                Ok((kind, apply_delta(&base, &delta)?))
            }
            _ => Err(format!("tip {} necunoscut in pachet", t)),
        }
    }

    pub fn has(&self, id: &Id) -> bool {
        self.fs.read(&self.loose_path(id)).is_some() || self.packs.iter().any(|p| p.index.binary_search_by(|(x, _)| x.cmp(id)).is_ok())
    }

    /// Writes a loose object (if it is not there yet) and returns its id.
    pub fn write_object(&mut self, kind: Kind, data: &[u8]) -> Result<Id, String> {
        let raw = framed(kind, data);
        let id = Id(sha1(&raw));
        if !self.has(&id) {
            let h = id.hex();
            self.fs.mkdir(&format!("{}/objects/{}", self.git, &h[..2]))?;
            self.fs.write(&self.loose_path(&id), &zlib_pack(&raw))?;
        }
        Ok(id)
    }

    pub fn commit(&self, id: &Id) -> Result<Commit, String> {
        match self.read(id)? {
            (Kind::Commit, d) => parse_commit(&d),
            (Kind::Tag, d) => {
                // An annotated tag: follow its "object" line.
                let t = String::from_utf8_lossy(&d).into_owned();
                let target = t.lines().find_map(|l| l.strip_prefix("object ")).and_then(Id::parse).ok_or("eticheta stricata")?;
                self.commit(&target)
            }
            (k, _) => Err(format!("{} e un {}, nu un commit", id.short(), k.name())),
        }
    }

    pub fn tree(&self, id: &Id) -> Result<Vec<TreeEntry>, String> {
        match self.read(id)? {
            (Kind::Tree, d) => parse_tree(&d),
            (k, _) => Err(format!("{} e un {}, nu un arbore", id.short(), k.name())),
        }
    }

    /// Every file of the tree `id`: path -> (mode, id).
    pub fn flatten(&self, id: &Id) -> Result<BTreeMap<String, (u32, Id)>, String> {
        let mut out = BTreeMap::new();
        self.flatten_into(id, "", &mut out, 0)?;
        Ok(out)
    }

    fn flatten_into(&self, id: &Id, prefix: &str, out: &mut BTreeMap<String, (u32, Id)>, depth: u32) -> Result<(), String> {
        if depth > 64 {
            return Err("arbore prea adanc".into());
        }
        for e in self.tree(id)? {
            let path = if prefix.is_empty() { e.name.clone() } else { format!("{}/{}", prefix, e.name) };
            if e.mode == MODE_DIR {
                self.flatten_into(&e.id, &path, out, depth + 1)?;
            } else {
                out.insert(path, (e.mode, e.id));
            }
        }
        Ok(())
    }

    // ---------------- refs

    fn packed_refs(&self) -> Vec<(String, Id)> {
        let Some(d) = self.fs.read(&join(&self.git, "packed-refs")) else { return Vec::new() };
        String::from_utf8_lossy(&d)
            .lines()
            .filter(|l| !l.starts_with('#') && !l.starts_with('^'))
            .filter_map(|l| {
                let (id, name) = l.split_once(' ')?;
                Some((name.trim().to_string(), Id::parse(id)?))
            })
            .collect()
    }

    /// The commit a full ref name points to ("refs/heads/main"), following symbolic refs.
    pub fn resolve(&self, name: &str) -> Option<Id> {
        let mut name = name.to_string();
        for _ in 0..5 {
            match self.fs.read(&join(&self.git, &name)) {
                Some(d) => {
                    let t = String::from_utf8_lossy(&d).trim().to_string();
                    match t.strip_prefix("ref: ") {
                        Some(r) => name = r.trim().to_string(),
                        None => return Id::parse(&t),
                    }
                }
                None => return self.packed_refs().into_iter().find(|(n, _)| *n == name).map(|(_, id)| id),
            }
        }
        None
    }

    pub fn head(&self) -> Result<Head, String> {
        let d = self.fs.read(&join(&self.git, "HEAD")).ok_or("lipseste .git/HEAD")?;
        let t = String::from_utf8_lossy(&d).trim().to_string();
        match t.strip_prefix("ref: ") {
            Some(r) => Ok(Head::Branch(r.trim().to_string(), self.resolve(r.trim()))),
            None => Id::parse(&t).map(Head::Detached).ok_or_else(|| "HEAD stricat".into()),
        }
    }

    pub fn head_commit(&self) -> Result<Option<Id>, String> {
        Ok(match self.head()? {
            Head::Branch(_, id) => id,
            Head::Detached(id) => Some(id),
        })
    }

    /// The branches: (short name, commit), sorted.
    pub fn branches(&self) -> Vec<(String, Id)> {
        let mut out: BTreeMap<String, Id> = BTreeMap::new();
        for (n, id) in self.packed_refs() {
            if let Some(s) = n.strip_prefix("refs/heads/") {
                out.insert(s.to_string(), id);
            }
        }
        let mut stack = alloc::vec![String::new()];
        while let Some(sub) = stack.pop() {
            let dir = join(&join(&self.git, "refs/heads"), &sub);
            for (name, is_dir) in self.fs.list(&dir).unwrap_or_default() {
                let short = if sub.is_empty() { name.clone() } else { format!("{}/{}", sub, name) };
                if is_dir {
                    stack.push(short);
                } else if let Some(id) = self.resolve(&format!("refs/heads/{}", short)) {
                    out.insert(short, id);
                }
            }
        }
        out.into_iter().collect()
    }

    /// A commit named by the user: HEAD, a branch, a tag, a full id or an unambiguous prefix (at least 4 characters).
    pub fn rev(&self, name: &str) -> Result<Id, String> {
        if name == "HEAD" {
            return self.head_commit()?.ok_or_else(|| "ramura nu are inca niciun commit".into());
        }
        for full in [format!("refs/heads/{}", name), format!("refs/tags/{}", name), name.to_string()] {
            if let Some(id) = self.resolve(&full) {
                return Ok(id);
            }
        }
        if let Some(id) = Id::parse(name) {
            return Ok(id);
        }
        let p = name.to_ascii_lowercase();
        if p.len() < 4 || !p.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("nu stiu ce e „{}”", name));
        }
        let mut found: BTreeSet<Id> = BTreeSet::new();
        for d in self.fs.list(&format!("{}/objects/{}", self.git, &p[..2])).unwrap_or_default() {
            let full = format!("{}{}", &p[..2], d.0);
            if full.starts_with(&p) {
                if let Some(id) = Id::parse(&full) {
                    found.insert(id);
                }
            }
        }
        for pack in &self.packs {
            for (id, _) in &pack.index {
                if id.hex().starts_with(&p) {
                    found.insert(*id);
                }
            }
        }
        match found.len() {
            1 => Ok(*found.iter().next().unwrap_or(&Id([0; 20]))),
            0 => Err(format!("niciun obiect nu incepe cu {}", name)),
            n => Err(format!("{} obiecte incep cu {}: da mai multe caractere", n, name)),
        }
    }

    /// Commits reachable from `start`, newest commit time first (as `git log` without options), at most `n`.
    pub fn log(&self, start: Id, n: usize) -> Result<Vec<(Id, Commit)>, String> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let mut frontier: Vec<(Id, Commit)> = Vec::new();
        seen.insert(start);
        frontier.push((start, self.commit(&start)?));
        while out.len() < n && !frontier.is_empty() {
            let mut best = 0;
            for (k, (_, c)) in frontier.iter().enumerate() {
                if c.committer.time > frontier[best].1.committer.time {
                    best = k;
                }
            }
            let (id, c) = frontier.remove(best);
            for p in &c.parents {
                if seen.insert(*p) {
                    frontier.push((*p, self.commit(p)?));
                }
            }
            out.push((id, c));
        }
        Ok(out)
    }

    // ---------------- index and work tree

    pub fn index(&self) -> Result<Vec<Entry>, String> {
        match self.fs.read(&join(&self.git, "index")) {
            Some(d) => parse_index(&d),
            None => Ok(Vec::new()),
        }
    }

    pub fn write_index(&mut self, entries: &[Entry]) -> Result<(), String> {
        let path = join(&self.git, "index");
        self.fs.write(&path, &index_bytes(entries))
    }

    fn work_path(&self, rel: &str) -> String {
        join(&self.work, rel)
    }

    pub fn read_work(&self, rel: &str) -> Option<Vec<u8>> {
        self.fs.read(&self.work_path(rel))
    }

    fn ignore_rules(&self) -> Ignore {
        let mut ig = Ignore::default();
        if let Some(d) = self.fs.read(&join(&self.git, "info/exclude")) {
            ig.add("", &String::from_utf8_lossy(&d));
        }
        ig
    }

    /// The files of the work tree that are not ignored (tracked or not), relative paths, sorted.
    pub fn work_files(&self) -> Vec<String> {
        let mut ig = self.ignore_rules();
        let mut out = Vec::new();
        self.walk("", &mut ig, &mut out, 0);
        out.sort();
        out
    }

    fn walk(&self, rel: &str, ig: &mut Ignore, out: &mut Vec<String>, depth: u32) {
        if depth > 64 {
            return;
        }
        let dir = self.work_path(rel);
        let Some(mut names) = self.fs.list(&dir) else { return };
        if let Some(d) = self.fs.read(&join(&dir, ".gitignore")) {
            ig.add(rel, &String::from_utf8_lossy(&d));
        }
        names.sort();
        for (name, is_dir) in names {
            if name == ".git" || name == "." || name == ".." {
                continue;
            }
            let path = if rel.is_empty() { name.clone() } else { format!("{}/{}", rel, name) };
            if ig.ignored(&path, is_dir) {
                continue;
            }
            if is_dir {
                // A repository inside (its own .git) is not ours to list.
                if self.fs.read(&join(&self.work_path(&path), ".git/HEAD")).is_some() {
                    continue;
                }
                self.walk(&path, ig, out, depth + 1);
            } else {
                out.push(path);
            }
        }
    }

    /// The tree of the HEAD commit as path -> (mode, id); empty before the first commit.
    pub fn head_files(&self) -> Result<BTreeMap<String, (u32, Id)>, String> {
        match self.head_commit()? {
            Some(id) => {
                let c = self.commit(&id)?;
                self.flatten(&c.tree)
            }
            None => Ok(BTreeMap::new()),
        }
    }

    /// `git status --porcelain`: (X = index against HEAD, Y = work tree against index, path), then the untracked
    /// files (a folder with no tracked file in it is listed once, as "folder/").
    pub fn status(&self) -> Result<(Vec<(char, char, String)>, Vec<String>), String> {
        let head = self.head_files()?;
        let index = self.index()?;
        let mut changed = Vec::new();
        let mut in_index: BTreeMap<&str, &Entry> = BTreeMap::new();
        for e in &index {
            if e.stage() != 0 {
                if !changed.iter().any(|(_, _, p): &(char, char, String)| *p == e.path) {
                    changed.push(('U', 'U', e.path.clone()));
                }
                continue;
            }
            in_index.insert(&e.path, e);
        }
        let mut paths: BTreeSet<&str> = head.keys().map(|s| s.as_str()).collect();
        paths.extend(in_index.keys());
        for p in paths {
            if changed.iter().any(|(_, _, q)| q == p) {
                continue;
            }
            let x = match (head.get(p), in_index.get(p)) {
                (None, Some(_)) => 'A',
                (Some(_), None) => 'D',
                (Some(h), Some(e)) if h.1 != e.id || h.0 != e.mode => 'M',
                _ => ' ',
            };
            let y = match in_index.get(p) {
                Some(e) if e.mode == MODE_LINK || e.mode == MODE_GITLINK => ' ',
                Some(e) => match self.read_work(p) {
                    None => 'D',
                    Some(d) if object_id(Kind::Blob, &d) != e.id => 'M',
                    Some(_) => ' ',
                },
                None => ' ',
            };
            if x != ' ' || y != ' ' {
                changed.push((x, y, p.to_string()));
            }
        }
        changed.sort_by(|a, b| a.2.as_bytes().cmp(b.2.as_bytes()));
        // Folders that hold a tracked file.
        let mut tracked_dirs: BTreeSet<String> = BTreeSet::new();
        for e in &index {
            let mut p = e.path.as_str();
            while let Some((d, _)) = p.rsplit_once('/') {
                tracked_dirs.insert(d.to_string());
                p = d;
            }
        }
        let mut untracked: Vec<String> = Vec::new();
        for f in self.work_files() {
            if in_index.contains_key(f.as_str()) || index.iter().any(|e| e.path == f) {
                continue;
            }
            let mut shown = f.clone();
            let mut at = 0;
            while let Some(k) = f[at..].find('/') {
                let dir = &f[..at + k];
                if !tracked_dirs.contains(dir) {
                    shown = format!("{}/", dir);
                    break;
                }
                at += k + 1;
            }
            if untracked.last() != Some(&shown) && !untracked.contains(&shown) {
                untracked.push(shown);
            }
        }
        untracked.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        Ok((changed, untracked))
    }

    /// `git add`: the files named (a folder or "." = everything under it, new files included, ignored ones left out;
    /// a tracked file missing from the work tree leaves the index). Returns how many entries changed.
    pub fn add(&mut self, wanted: &[&str]) -> Result<usize, String> {
        let mut index = self.index()?;
        if index.iter().any(|e| e.stage() != 0) {
            return Err("un conflict de unire e in curs: rezolva-l pe TUF / Windows".into());
        }
        let work_files = self.work_files();
        let under = |w: &str, p: &str| w == "." || w.is_empty() || p == w || p.starts_with(&format!("{}/", w.trim_end_matches('/')));
        let mut todo: BTreeSet<String> = BTreeSet::new();
        for w in wanted {
            let w = w.trim_start_matches("./");
            let before = todo.len();
            for e in &index {
                if under(w, &e.path) {
                    todo.insert(e.path.clone());
                }
            }
            for f in &work_files {
                if under(w, f) {
                    todo.insert(f.clone());
                }
            }
            if todo.len() == before && !index.iter().any(|e| under(w, &e.path)) {
                if self.read_work(w).is_some() {
                    return Err(format!("{} e ignorat (.gitignore)", w));
                }
                return Err(format!("{}: nu exista", w));
            }
        }
        let mut changed = 0;
        for p in todo {
            let pos = index.iter().position(|e| e.path == p);
            match self.read_work(&p) {
                None => {
                    if let Some(k) = pos {
                        index.remove(k);
                        changed += 1;
                    }
                }
                Some(data) => {
                    if let Some(k) = pos {
                        if index[k].mode == MODE_LINK || index[k].mode == MODE_GITLINK {
                            continue;
                        }
                    }
                    let id = self.write_object(Kind::Blob, &data)?;
                    match pos {
                        Some(k) if index[k].id == id => {}
                        Some(k) => {
                            let mode = index[k].mode;
                            index[k] = Entry::new(&p, mode, data.len(), id);
                            changed += 1;
                        }
                        None => {
                            index.push(Entry::new(&p, MODE_FILE, data.len(), id));
                            changed += 1;
                        }
                    }
                }
            }
        }
        self.write_index(&index)?;
        Ok(changed)
    }

    /// Writes the trees of the index; returns the root tree.
    pub fn write_tree(&mut self) -> Result<Id, String> {
        let index = self.index()?;
        if index.iter().any(|e| e.stage() != 0) {
            return Err("un conflict de unire e in curs".into());
        }
        let files: Vec<(String, u32, Id)> = index.iter().map(|e| (e.path.clone(), e.mode, e.id)).collect();
        self.tree_of(&files, 0)
    }

    fn tree_of(&mut self, files: &[(String, u32, Id)], depth: u32) -> Result<Id, String> {
        if depth > 64 {
            return Err("arbore prea adanc".into());
        }
        let mut entries = Vec::new();
        let mut groups: BTreeMap<String, Vec<(String, u32, Id)>> = BTreeMap::new();
        for (p, mode, id) in files {
            match p.split_once('/') {
                Some((dir, rest)) => groups.entry(dir.to_string()).or_default().push((rest.to_string(), *mode, *id)),
                None => entries.push(TreeEntry { mode: *mode, name: p.clone(), id: *id }),
            }
        }
        for (dir, sub) in groups {
            let id = self.tree_of(&sub, depth + 1)?;
            entries.push(TreeEntry { mode: MODE_DIR, name: dir, id });
        }
        let bytes = tree_bytes(&entries);
        self.write_object(Kind::Tree, &bytes)
    }

    /// `git commit -m`: a commit of the index on the current branch. `who` = "Name <email>", `time` = seconds since
    /// 1970 (UTC), `tz_min` = the time zone in minutes. Err if nothing changed since HEAD.
    pub fn commit_index(&mut self, message: &str, who: &str, time: i64, tz_min: i32) -> Result<Id, String> {
        if who.contains('\n') || !who.contains('<') || !who.ends_with('>') {
            return Err("autorul trebuie sa fie „Nume <email>”".into());
        }
        let message = message.trim_end();
        if message.is_empty() {
            return Err("mesajul commit-ului e gol".into());
        }
        let tree = self.write_tree()?;
        let parent = self.head_commit()?;
        if let Some(p) = parent {
            if self.commit(&p)?.tree == tree {
                return Err("nimic nou de salvat (indexul e la fel ca ultimul commit)".into());
            }
        }
        let tz = tz_text(tz_min);
        let mut text = format!("tree {}\n", tree.hex());
        if let Some(p) = parent {
            text.push_str(&format!("parent {}\n", p.hex()));
        }
        text.push_str(&format!("author {} {} {}\ncommitter {} {} {}\n\n{}\n", who, time, tz, who, time, tz, message));
        let id = self.write_object(Kind::Commit, text.as_bytes())?;
        match self.head()? {
            Head::Branch(r, _) => {
                let path = join(&self.git, &r);
                if let Some((dir, _)) = path.rsplit_once('/') {
                    let base = join(&self.git, "refs");
                    // Folders of a branch name with '/' (e.g. os/proba).
                    let mut at = base.clone();
                    for part in dir.strip_prefix(&base).unwrap_or("").split('/').filter(|s| !s.is_empty()) {
                        at = join(&at, part);
                        self.fs.mkdir(&at)?;
                    }
                }
                self.fs.write(&path, format!("{}\n", id.hex()).as_bytes())?;
            }
            Head::Detached(_) => self.fs.write(&join(&self.git, "HEAD"), format!("{}\n", id.hex()).as_bytes())?,
        }
        Ok(id)
    }

    /// `git diff [paths]`: the work tree against the index, in Git's unified format.
    pub fn diff_work(&self, only: &[&str]) -> Result<String, String> {
        let index = self.index()?;
        let mut out = String::new();
        for e in &index {
            if e.stage() != 0 || e.mode == MODE_LINK || e.mode == MODE_GITLINK {
                continue;
            }
            if !only.is_empty() && !only.iter().any(|w| { let w = w.trim_start_matches("./").trim_end_matches('/'); w == "." || e.path == w || e.path.starts_with(&format!("{}/", w)) }) {
                continue;
            }
            let new = self.read_work(&e.path);
            if let Some(d) = &new {
                if object_id(Kind::Blob, d) == e.id {
                    continue;
                }
            }
            let (_, old) = self.read(&e.id)?;
            out.push_str(&file_diff(&e.path, e.mode, &e.id, &old, new.as_deref()));
        }
        Ok(out)
    }

    /// `git show --name-status`: what a commit changed against its first parent: ('A' | 'M' | 'D', path).
    pub fn changes(&self, id: &Id) -> Result<Vec<(char, String)>, String> {
        let c = self.commit(id)?;
        let now = self.flatten(&c.tree)?;
        let before = match c.parents.first() {
            Some(p) => self.flatten(&self.commit(p)?.tree)?,
            None => BTreeMap::new(),
        };
        let mut out = Vec::new();
        let mut paths: BTreeSet<&String> = now.keys().collect();
        paths.extend(before.keys());
        for p in paths {
            match (before.get(p), now.get(p)) {
                (None, Some(_)) => out.push(('A', p.clone())),
                (Some(_), None) => out.push(('D', p.clone())),
                (Some(a), Some(b)) if a != b => out.push(('M', p.clone())),
                _ => {}
            }
        }
        Ok(out)
    }
}

fn parse_idx(d: &[u8]) -> Result<Vec<(Id, usize)>, String> {
    if d.len() < 8 + 1024 + 40 || d[..4] != [0xff, b't', b'O', b'c'] || be32(d, 4)? != 2 {
        return Err("doar fisiere .idx versiunea 2".into());
    }
    if sha1(&d[..d.len() - 20]) != d[d.len() - 20..] {
        return Err("suma SHA-1 a .idx e gresita".into());
    }
    let n = be32(d, 8 + 255 * 4)? as usize;
    let ids = 8 + 1024;
    let offs = ids + n * 20 + n * 4;
    let large = offs + n * 4;
    if d.len() < large + 40 {
        return Err(".idx taiat".into());
    }
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let id = Id::from_slice(&d[ids + k * 20..]).ok_or(".idx taiat")?;
        let o = be32(d, offs + k * 4)?;
        let off = if o & 0x8000_0000 != 0 {
            let j = large + (o & 0x7fff_ffff) as usize * 8;
            let b = d.get(j..j + 8).ok_or(".idx taiat")?;
            u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as usize
        } else {
            o as usize
        };
        out.push((id, off));
    }
    Ok(out)
}

/// "+0200" from minutes.
pub fn tz_text(min: i32) -> String {
    let sign = if min < 0 { '-' } else { '+' };
    let m = min.unsigned_abs();
    format!("{}{:02}{:02}", sign, m / 60, m % 60)
}

fn tz_minutes(tz: &str) -> i64 {
    let b = tz.as_bytes();
    if b.len() != 5 {
        return 0;
    }
    let v: i64 = tz[1..3].parse::<i64>().unwrap_or(0) * 60 + tz[3..5].parse::<i64>().unwrap_or(0);
    if b[0] == b'-' { -v } else { v }
}

/// Days since 1970-01-01 of a date (proleptic Gregorian).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

/// "2026-12-05 19:23:00 +0200" (as `git log --date=iso`).
pub fn date_text(p: &Person) -> String {
    let t = p.time + tz_minutes(&p.tz) * 60;
    let (y, m, d) = civil_from_days(t.div_euclid(86400));
    let s = t.rem_euclid(86400);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02} {}", y, m, d, s / 3600, s / 60 % 60, s % 60, p.tz)
}

/// A path as `git status` writes it (core.quotePath): in quotes, with octal escapes, if it has unusual bytes.
pub fn quote_path(p: &str) -> String {
    if !p.bytes().any(|b| b < 0x20 || b >= 0x7f || b == b'"' || b == b'\\') {
        return p.to_string();
    }
    let mut s = String::from("\"");
    for b in p.bytes() {
        match b {
            b'"' => s.push_str("\\\""),
            b'\\' => s.push_str("\\\\"),
            b'\t' => s.push_str("\\t"),
            b'\n' => s.push_str("\\n"),
            b'\r' => s.push_str("\\r"),
            0x07 => s.push_str("\\a"),
            0x08 => s.push_str("\\b"),
            0x0b => s.push_str("\\v"),
            0x0c => s.push_str("\\f"),
            0x20..=0x7e => s.push(b as char),
            _ => s.push_str(&format!("\\{:03o}", b)),
        }
    }
    s.push('"');
    s
}

/// The lines of a text for the diff; a last line without '\n' carries Git's marker, so it differs from the same line
/// with one and prints as Git prints it.
fn diff_lines(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text.split('\n').map(|s| s.to_string()).collect();
    if text.ends_with('\n') || text.is_empty() {
        v.pop();
    } else if let Some(last) = v.last_mut() {
        last.push_str("\n\\ No newline at end of file");
    }
    v
}

/// Git's default "function" context of a hunk header: the nearest line above the hunk that starts with a letter, '_'
/// or '$', cut to 80 bytes, trailing spaces dropped.
fn func_context(old: &[String], first: usize) -> Option<String> {
    (0..first.min(old.len())).rev().map(|k| &old[k]).find(|l| l.as_bytes().first().is_some_and(|&c| c.is_ascii_alphabetic() || c == b'_' || c == b'$')).map(|l| {
        let l = l.split('\n').next().unwrap_or("");
        let mut end = l.len().min(80);
        while !l.is_char_boundary(end) {
            end -= 1;
        }
        l[..end].trim_end().to_string()
    })
}

/// The diff of one file, as `git diff` writes it (`new` = None: deleted).
pub fn file_diff(path: &str, mode: u32, old_id: &Id, old: &[u8], new: Option<&[u8]>) -> String {
    let mut out = format!("diff --git a/{} b/{}\n", path, path);
    let new_id = new.map(|d| object_id(Kind::Blob, d));
    match &new_id {
        None => out.push_str(&format!("deleted file mode {:o}\nindex {}..0000000\n", mode, old_id.short())),
        Some(n) => out.push_str(&format!("index {}..{} {:o}\n", old_id.short(), n.short(), mode)),
    }
    let binary = |d: &[u8]| d[..d.len().min(8000)].contains(&0);
    let new_bytes = new.unwrap_or(&[]);
    let b_name = if new.is_some() { format!("b/{}", path) } else { "/dev/null".to_string() };
    if binary(old) || binary(new_bytes) {
        out.push_str(&format!("Binary files a/{} and {} differ\n", path, b_name));
        return out;
    }
    let a_text = String::from_utf8_lossy(old).into_owned();
    let b_text = String::from_utf8_lossy(new_bytes).into_owned();
    let a = diff_lines(&a_text);
    let b = diff_lines(&b_text);
    let ar: Vec<&str> = a.iter().map(|s| s.as_str()).collect();
    let br: Vec<&str> = b.iter().map(|s| s.as_str()).collect();
    let body = diff::unified(&ar, &br, &format!("a/{}", path), &b_name, 3);
    for line in body.lines() {
        if let Some(rest) = line.strip_prefix("@@ -") {
            let start: usize = rest.split([',', ' ']).next().and_then(|s| s.parse().ok()).unwrap_or(0);
            let len_zero = rest.split(' ').next().is_some_and(|r| r.ends_with(",0"));
            // The hunk's first old line (1-based `start`; an empty old side starts after line `start`).
            let first = if len_zero { start } else { start.saturating_sub(1) };
            match func_context(&a, first) {
                Some(f) if !f.is_empty() => out.push_str(&format!("{} {}\n", line, f)),
                _ => out.push_str(&format!("{}\n", line)),
            }
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

// ---------------------------------------------------------------- the commands

/// What the commands need from outside: the time and the author (from the settings).
pub struct Context<'a> {
    /// Seconds since 1970 (UTC) and the time zone in minutes; None if the computer has no clock.
    pub now: Option<(i64, i32)>,
    /// "Name <email>" from the settings (`git_autor`).
    pub author: Option<&'a str>,
}

pub const USAGE: &str = "folosire: git [-C <dosar>] <comanda>\n\
  init <dosar>              depozit nou (ramura main)\n\
  status [--scurt]          ce s-a schimbat (fata de index si de ultimul commit)\n\
  diff [fisiere]            diferentele fata de index\n\
  adauga <fisiere|dosar|.>  pune schimbarile in index (si: add)\n\
  commit -m \"mesaj\"         salveaza indexul ca un commit (autorul: git_autor din setari; -F <fisier>)\n\
  log [-n N] [--scurt]      istoria (cele mai noi sus)\n\
  show <commit>             un commit si fisierele schimbate\n\
  ramuri                    ramurile (si: branch)\n\
  ramura-noua <nume>        o ramura noua la commit-ul curent; treci pe ea\n\
  clone <https://…> <dosar> copia unui depozit de pe server (ramura lui implicita scoasa)\n\
  fetch                     ramurile de pe origin in origin/<ramura>\n\
  pull                      fetch + ramura curenta dusa inainte (doar fast-forward)\n\
  push [ramura] [--da]      trimite o ramura permisa (os/*; niciodata main, niciodata force)\n\
Fara unire, rebase, stash. Push: tokenul din seif (/usb/git.token), lista din /usb/config/git.conf.\n";

/// Runs one command on the repository at `dir`; (exit code, text to print). 0 = done, 1 = nothing to do / refused,
/// 2 = an error.
pub fn command<F: Fs>(fs: F, dir: &str, args: &[&str], cx: &Context) -> (i32, String) {
    let Some(&cmd) = args.first() else { return (2, USAGE.to_string()) };
    if cmd == "init" {
        let target = args.get(1).copied().unwrap_or(dir);
        return match Repo::init(fs, target) {
            Ok(_) => (0, format!("depozit nou in {} (ramura main)\n", target)),
            Err(e) => (2, format!("git: {}\n", e)),
        };
    }
    let mut repo = match Repo::open(fs, dir) {
        Ok(r) => r,
        Err(e) => return (2, format!("git: {}\n", e)),
    };
    let rest = &args[1..];
    let r = match cmd {
        "status" => cmd_status(&repo, rest.contains(&"--scurt") || rest.contains(&"--porcelain")),
        "diff" => repo.diff_work(rest).map(|t| (0, t)),
        "adauga" | "add" => {
            if rest.is_empty() {
                Ok((1, "git adauga: spune ce fisiere (sau . pentru tot)\n".to_string()))
            } else {
                repo.add(rest).map(|n| (0, format!("{} schimbari puse in index\n", n)))
            }
        }
        "commit" => cmd_commit(&mut repo, rest, cx),
        "log" => cmd_log(&repo, rest),
        "show" => cmd_show(&repo, rest),
        "ramuri" | "branch" => cmd_branches(&repo),
        "ramura-noua" => cmd_new_branch(&mut repo, rest),
        _ => Ok((2, format!("git: comanda „{}” nu exista\n{}", cmd, USAGE))),
    };
    r.unwrap_or_else(|e| (2, format!("git: {}\n", e)))
}

fn cmd_status<F: Fs>(repo: &Repo<F>, short: bool) -> Result<(i32, String), String> {
    let (changed, untracked) = repo.status()?;
    let mut out = String::new();
    if short {
        for (x, y, p) in &changed {
            out.push_str(&format!("{}{} {}\n", x, y, quote_path(p)));
        }
        for p in &untracked {
            out.push_str(&format!("?? {}\n", quote_path(p)));
        }
        return Ok((0, out));
    }
    match repo.head()? {
        Head::Branch(r, id) => {
            out.push_str(&format!("Pe ramura {}{}\n", r.trim_start_matches("refs/heads/"), if id.is_none() { " (inca fara commit)" } else { "" }))
        }
        Head::Detached(id) => out.push_str(&format!("HEAD detasat la {}\n", id.short())),
    }
    let staged: Vec<_> = changed.iter().filter(|(x, _, _)| *x != ' ' && *x != 'U').collect();
    let work: Vec<_> = changed.iter().filter(|(_, y, _)| *y != ' ' && *y != 'U').collect();
    let conflicts: Vec<_> = changed.iter().filter(|(x, _, _)| *x == 'U').collect();
    let word = |c: char| match c {
        'A' => "nou",
        'D' => "sters",
        _ => "schimbat",
    };
    if !staged.is_empty() {
        out.push_str("Pregatite pentru commit:\n");
        for (x, _, p) in &staged {
            out.push_str(&format!("  {:9} {}\n", word(*x), quote_path(p)));
        }
    }
    if !work.is_empty() {
        out.push_str("Schimbate, nepuse in index (git adauga):\n");
        for (_, y, p) in &work {
            out.push_str(&format!("  {:9} {}\n", word(*y), quote_path(p)));
        }
    }
    if !conflicts.is_empty() {
        out.push_str("In conflict (rezolva pe TUF / Windows):\n");
        for (_, _, p) in &conflicts {
            out.push_str(&format!("  {}\n", quote_path(p)));
        }
    }
    if !untracked.is_empty() {
        out.push_str("Neurmarite (git adauga ca sa intre):\n");
        for p in &untracked {
            out.push_str(&format!("  {}\n", quote_path(p)));
        }
    }
    if changed.is_empty() && untracked.is_empty() {
        out.push_str("Nimic schimbat: totul e salvat.\n");
    }
    Ok((0, out))
}

fn cmd_commit<F: Fs>(repo: &mut Repo<F>, rest: &[&str], cx: &Context) -> Result<(i32, String), String> {
    // `-F <file>`: the message from a file (P6-469: Claude's app, whose shell line cannot hold spaces in one word).
    let from_file;
    let msg = match rest {
        ["-m", m, ..] => *m,
        ["-F", f, ..] => {
            from_file = repo.fs.read(f).map(|d| String::from_utf8_lossy(&d).into_owned()).ok_or_else(|| format!("nu pot citi {}", f))?;
            from_file.as_str()
        }
        _ => return Ok((2, "git commit: folosire: git commit -m \"mesaj\" (sau -F <fisier>)\n".to_string())),
    };
    let Some(who) = cx.author else {
        return Ok((1, "git commit: lipseste autorul: pune in setari git_autor = \"Nume <email>\"\n".to_string()));
    };
    let Some((time, tz)) = cx.now else { return Ok((1, "git commit: calculatorul nu are ceas\n".to_string())) };
    match repo.commit_index(msg, who, time, tz) {
        Ok(id) => {
            let branch = match repo.head()? {
                Head::Branch(r, _) => r.trim_start_matches("refs/heads/").to_string(),
                Head::Detached(_) => "HEAD detasat".to_string(),
            };
            Ok((0, format!("[{} {}] {}\n", branch, id.short(), msg.lines().next().unwrap_or(""))))
        }
        Err(e) if e.starts_with("nimic nou") => Ok((1, format!("git commit: {}\n", e))),
        Err(e) => Err(e),
    }
}

fn cmd_log<F: Fs>(repo: &Repo<F>, rest: &[&str]) -> Result<(i32, String), String> {
    let mut n = usize::MAX;
    let mut short = false;
    let mut start = None;
    let mut i = 0;
    while i < rest.len() {
        match rest[i] {
            "-n" => {
                n = rest.get(i + 1).and_then(|s| s.parse().ok()).ok_or("git log: -n cere un numar")?;
                i += 1;
            }
            "--scurt" | "--oneline" => short = true,
            s if s.starts_with('-') && s[1..].parse::<usize>().is_ok() => n = s[1..].parse().unwrap_or(n),
            s => start = Some(s),
        }
        i += 1;
    }
    let Some(id) = (match start {
        Some(s) => Some(repo.rev(s)?),
        None => repo.head_commit()?,
    }) else {
        return Ok((0, "nicio istorie inca (niciun commit)\n".to_string()));
    };
    let mut out = String::new();
    for (id, c) in repo.log(id, n)? {
        if short {
            out.push_str(&format!("{} {}\n", id.hex(), subject(&c.message)));
        } else {
            out.push_str(&format!("commit {}\nAutor: {}\nData:  {}\n\n", id.hex(), c.author.who, date_text(&c.author)));
            for l in c.message.trim_end().lines() {
                out.push_str(&format!("    {}\n", l));
            }
            out.push('\n');
        }
    }
    Ok((0, out))
}

/// The subject of a message as `git log --format=%s` gives it: the first paragraph, its lines joined by spaces.
pub fn subject(message: &str) -> String {
    let mut out = String::new();
    for l in message.lines().skip_while(|l| l.trim().is_empty()) {
        if l.trim().is_empty() {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(l.trim());
    }
    out
}

fn cmd_show<F: Fs>(repo: &Repo<F>, rest: &[&str]) -> Result<(i32, String), String> {
    let id = repo.rev(rest.first().copied().unwrap_or("HEAD"))?;
    let c = repo.commit(&id)?;
    let mut out = format!("commit {}\nAutor: {}\nData:  {}\n", id.hex(), c.author.who, date_text(&c.author));
    if c.parents.len() > 1 {
        out.push_str(&format!("Unire: {}\n", c.parents.iter().map(|p| p.short()).collect::<Vec<_>>().join(" ")));
    }
    out.push('\n');
    for l in c.message.trim_end().lines() {
        out.push_str(&format!("    {}\n", l));
    }
    out.push('\n');
    for (k, p) in repo.changes(&id)? {
        out.push_str(&format!("{}\t{}\n", k, quote_path(&p)));
    }
    Ok((0, out))
}

/// `git ramura-noua <nume>`: a branch at the current commit, and HEAD moved to it (the files do not change).
fn cmd_new_branch<F: Fs>(repo: &mut Repo<F>, rest: &[&str]) -> Result<(i32, String), String> {
    let Some(name) = rest.first() else { return Ok((2, "git ramura-noua <nume>\n".into())) };
    if !valid_branch(name) {
        return Ok((2, format!("git: nume de ramura nepermis: {}\n", name)));
    }
    let r = format!("refs/heads/{}", name);
    if repo.resolve(&r).is_some() {
        return Ok((1, format!("git: ramura {} exista deja\n", name)));
    }
    let id = repo.head_commit()?.ok_or("inca niciun commit: fa primul commit intai")?;
    repo.write_ref(&r, &id)?;
    repo.fs.write(&join(&repo.git, "HEAD"), format!("ref: {}\n", r).as_bytes())?;
    Ok((0, format!("ramura noua {} la {} (acum esti pe ea)\n", name, id.short())))
}

fn cmd_branches<F: Fs>(repo: &Repo<F>) -> Result<(i32, String), String> {
    let current = match repo.head()? {
        Head::Branch(r, _) => Some(r.trim_start_matches("refs/heads/").to_string()),
        Head::Detached(_) => None,
    };
    let mut out = String::new();
    let list = repo.branches();
    if current.is_none() {
        out.push_str("* (HEAD detasat)\n");
    }
    for (name, _) in &list {
        out.push_str(&format!("{} {}\n", if Some(name) == current.as_ref() { "*" } else { " " }, name));
    }
    if let Some(c) = &current {
        if !list.iter().any(|(n, _)| n == c) {
            out.push_str(&format!("* {} (inca fara commit)\n", c));
        }
    }
    Ok((0, out))
}

// ================================================================ network (PLAN-OS 4.1, P6-TUF-62 steps 4–5)
//
// The "smart HTTP" protocol, version 0 (gitprotocol-http, gitprotocol-pack, gitformat-pack): `info/refs` lists the
// remote branches, `git-upload-pack` sends a pack with what we lack, `git-receive-pack` takes our pack and moves one
// branch. The HTTPS itself (TLS checked, the token) is outside, behind `Transport`; here only the bytes Git exchanges.
// Limits (with intent): pull = fast-forward only, push = one branch, never `main` / `master`, never force, only the
// branches and repositories of the push policy (the centre's answers 1–2 of the P6-TUF-62 plan).

/// The HTTP side: the bin gives HTTPS (with the token), the native test gives `git http-backend`.
pub trait Transport {
    /// GET `<url>/info/refs?service=<service>`: the body of a 200 answer.
    fn info_refs(&mut self, service: &str) -> Result<Vec<u8>, String>;
    /// POST `<url>/<service>` with `body`: the body of a 200 answer.
    fn rpc(&mut self, service: &str, body: &[u8]) -> Result<Vec<u8>, String>;
}

/// Who may receive a push: branch patterns (`os/*`, `wip/*`) and repository address prefixes.
pub struct PushPolicy {
    pub branches: Vec<String>,
    pub repos: Vec<String>,
}

const AGENT: &str = "agent=cyber-universe-git/1";
const ZERO: Id = Id([0; 20]);

/// One pkt-line: four hex digits of the length (themselves included), then the data.
pub fn pkt(data: &[u8]) -> Vec<u8> {
    let mut v = format!("{:04x}", data.len() + 4).into_bytes();
    v.extend_from_slice(data);
    v
}

/// The pkt-lines of `d`: `None` for the special ones (flush 0000, delim 0001, end 0002).
pub fn pkts(d: &[u8]) -> Result<Vec<Option<&[u8]>>, String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < d.len() {
        let h = d.get(i..i + 4).ok_or("pkt-line taiat")?;
        let n = usize::from_str_radix(core::str::from_utf8(h).map_err(|_| "pkt-line stricat")?, 16).map_err(|_| "pkt-line stricat")?;
        if n < 4 {
            out.push(None);
            i += 4;
            continue;
        }
        let p = d.get(i + 4..i + n).ok_or("pkt-line taiat")?;
        out.push(Some(p));
        i += n;
    }
    Ok(out)
}

/// The refs and capabilities of an `info/refs` answer (or of the start of a v0 answer).
pub fn parse_advert(d: &[u8], service: &str) -> Result<(Vec<(String, Id)>, String), String> {
    let lines = pkts(d)?;
    let mut refs = Vec::new();
    let mut caps = String::new();
    let mut first = true;
    for l in lines.into_iter().flatten() {
        let t = l.strip_suffix(b"\n").unwrap_or(l);
        if t.starts_with(b"# service=") {
            if t != format!("# service={}", service).as_bytes() {
                return Err("serverul a raspuns pentru alt serviciu".into());
            }
            continue;
        }
        if t.starts_with(b"ERR ") {
            return Err(format!("serverul spune: {}", String::from_utf8_lossy(&t[4..])));
        }
        if t.starts_with(b"version 2") {
            return Err("serverul vorbeste doar protocolul v2".into());
        }
        let (main, c) = match t.iter().position(|&b| b == 0) {
            Some(z) => (&t[..z], Some(&t[z + 1..])),
            None => (t, None),
        };
        if first {
            if let Some(c) = c {
                caps = String::from_utf8_lossy(c).into_owned();
            }
            first = false;
        }
        let s = String::from_utf8_lossy(main);
        let (id, name) = s.split_once(' ').ok_or("rand de ref stricat")?;
        let id = Id::parse(id).ok_or("id de ref stricat")?;
        if name == "capabilities^{}" || name.ends_with("^{}") {
            continue;
        }
        refs.push((name.to_string(), id));
    }
    Ok((refs, caps))
}

fn has_cap(caps: &str, c: &str) -> bool {
    caps.split(' ').any(|x| x == c)
}

/// The band-1 bytes of a side-band answer (band 2 = progress, dropped; band 3 = an error). Lines before the bands
/// (`NAK`, `ACK …`) are skipped.
pub fn demux(d: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for l in pkts(d)?.into_iter().flatten() {
        if l.starts_with(b"NAK") || l.starts_with(b"ACK ") || l.starts_with(b"shallow ") {
            continue;
        }
        if l.starts_with(b"ERR ") {
            return Err(format!("serverul spune: {}", String::from_utf8_lossy(&l[4..]).trim_end()));
        }
        match l.first() {
            Some(1) => out.extend_from_slice(&l[1..]),
            Some(2) => {}
            Some(3) => return Err(format!("serverul spune: {}", String::from_utf8_lossy(&l[1..]).trim_end())),
            _ => return Err("raspuns side-band de neinteles".into()),
        }
    }
    Ok(out)
}

/// The id written in a pack's header byte for each kind.
fn pack_type(k: Kind) -> u8 {
    match k {
        Kind::Commit => 1,
        Kind::Tree => 2,
        Kind::Blob => 3,
        Kind::Tag => 4,
    }
}

/// A pack without deltas holding `objects` (gitformat-pack, version 2).
pub fn pack_bytes(objects: &[(Kind, Vec<u8>)]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(b"PACK");
    v.extend_from_slice(&2u32.to_be_bytes());
    v.extend_from_slice(&(objects.len() as u32).to_be_bytes());
    for (k, data) in objects {
        let mut size = data.len();
        let mut c = (pack_type(*k) << 4) | (size & 15) as u8;
        size >>= 4;
        while size > 0 {
            v.push(c | 0x80);
            c = (size & 0x7f) as u8;
            size >>= 7;
        }
        v.push(c);
        v.extend_from_slice(&zlib_pack(data));
    }
    let sum = sha1(&v);
    v.extend_from_slice(&sum);
    v
}

/// An .idx version 2 for `entries` (id, offset, CRC-32 of the packed bytes) of the pack whose checksum is `pack_sum`.
fn idx_bytes(entries: &mut [(Id, usize, u32)], pack_sum: &[u8]) -> Vec<u8> {
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut v = alloc::vec![0xff, b't', b'O', b'c'];
    v.extend_from_slice(&2u32.to_be_bytes());
    let mut fan = [0u32; 256];
    for (id, _, _) in entries.iter() {
        fan[id.0[0] as usize] += 1;
    }
    let mut total = 0;
    for f in fan.iter_mut() {
        total += *f;
        *f = total;
    }
    for f in fan {
        v.extend_from_slice(&f.to_be_bytes());
    }
    for (id, _, _) in entries.iter() {
        v.extend_from_slice(&id.0);
    }
    for (_, _, crc) in entries.iter() {
        v.extend_from_slice(&crc.to_be_bytes());
    }
    for (_, off, _) in entries.iter() {
        v.extend_from_slice(&(*off as u32).to_be_bytes());
    }
    v.extend_from_slice(pack_sum);
    let s = sha1(&v);
    v.extend_from_slice(&s);
    v
}

/// The remote's address from `.git/config` (`[remote "origin"] url = …`).
fn config_url(cfg: &str) -> Option<String> {
    let mut in_origin = false;
    for l in cfg.lines() {
        let l = l.trim();
        if l.starts_with('[') {
            in_origin = l.replace(' ', "") == "[remote\"origin\"]";
            continue;
        }
        if in_origin {
            if let Some((k, v)) = l.split_once('=') {
                if k.trim() == "url" {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

/// A branch name Git accepts and we can store on FAT: parts of letters, digits, '-', '_', '.', separated by '/'.
pub fn valid_branch(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 200
        && b.split('/').all(|p| {
            !p.is_empty() && !p.starts_with('.') && !p.ends_with(".lock") && p.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c == b'.')
        })
        && !b.contains("..")
}

/// `os/*` matches `os/x` and `os/a/b`; a pattern without '*' must be equal.
fn branch_allowed(patterns: &[String], b: &str) -> bool {
    patterns.iter().any(|p| match p.strip_suffix('*') {
        Some(pre) => b.starts_with(pre) && b.len() > pre.len(),
        None => p == b,
    })
}

impl<F: Fs> Repo<F> {
    /// Writes a ref ("refs/remotes/origin/os/x"), making the folders of its name.
    pub fn write_ref(&mut self, name: &str, id: &Id) -> Result<(), String> {
        let mut at = self.git.clone();
        let parts: Vec<&str> = name.split('/').collect();
        for part in &parts[..parts.len() - 1] {
            at = join(&at, part);
            self.fs.mkdir(&at)?;
        }
        self.fs.write(&join(&self.git, name), format!("{}\n", id.hex()).as_bytes())
    }

    pub fn remote_url(&self) -> Option<String> {
        self.fs.read(&join(&self.git, "config")).and_then(|c| config_url(&String::from_utf8_lossy(&c)))
    }

    /// Keeps a pack from a server: every object checked (the pack's SHA-1, each object's id worked out), then the
    /// `.pack` and its `.idx` written in `objects/pack/`. Returns the number of objects.
    pub fn store_pack(&mut self, data: Vec<u8>) -> Result<usize, String> {
        if data.len() < 32 || &data[..4] != b"PACK" {
            return Err("raspunsul nu e un pachet Git".into());
        }
        if data.len() > MAX_OBJECT {
            return Err("pachet prea mare (peste 64 MiB)".into());
        }
        let ver = be32(&data, 4)?;
        if ver != 2 && ver != 3 {
            return Err(format!("pachet versiunea {} necunoscuta", ver));
        }
        let count = be32(&data, 8)? as usize;
        let end = data.len() - 20;
        if sha1(&data[..end]) != data[end..] {
            return Err("suma SHA-1 a pachetului e gresita (date stricate pe drum)".into());
        }
        // The entries' places: walk the headers, inflate each to learn where the next starts.
        let mut offs: Vec<(usize, usize)> = Vec::with_capacity(count);
        let mut i = 12;
        for _ in 0..count {
            let start = i;
            let mut c = *data.get(i).ok_or("pachet taiat")?;
            i += 1;
            let t = (c >> 4) & 7;
            let (mut size, mut shift) = ((c & 15) as usize, 4);
            while c & 0x80 != 0 {
                c = *data.get(i).ok_or("pachet taiat")?;
                i += 1;
                if shift > 56 {
                    return Err("marime stricata in pachet".into());
                }
                size |= ((c & 0x7f) as usize) << shift;
                shift += 7;
            }
            match t {
                6 => {
                    while *data.get(i).ok_or("pachet taiat")? & 0x80 != 0 {
                        i += 1;
                    }
                    i += 1;
                }
                7 => i += 20,
                1..=4 => {}
                _ => return Err(format!("tip {} necunoscut in pachet", t)),
            }
            if i >= end {
                return Err("pachet taiat".into());
            }
            let (_, used) = png::zlib_counted(&data[i..end], size.max(1)).map_err(|e| format!("pachet: {}", e))?;
            i += used;
            offs.push((start, i));
        }
        if i != end {
            return Err("pachetul are octeti in plus dupa obiecte".into());
        }
        // The ids: read each entry as the repository would (deltas included), with this pack in the list.
        let sum: Vec<u8> = data[end..].to_vec();
        let p = self.packs.len();
        self.packs.push(Pack { data, index: Vec::new() });
        let mut entries: Vec<(Id, usize, u32)> = Vec::with_capacity(count);
        let mut todo: Vec<(usize, usize)> = offs;
        let mut fail = String::new();
        while !todo.is_empty() {
            let mut later = Vec::new();
            for (start, stop) in todo.iter().copied() {
                match self.pack_entry(p, start, 0) {
                    Ok((kind, obj)) => {
                        let id = object_id(kind, &obj);
                        let crc = crate::arhiva::crc32(&self.packs[p].data[start..stop]);
                        let ix = &mut self.packs[p].index;
                        if let Err(k) = ix.binary_search_by(|(x, _)| x.cmp(&id)) {
                            ix.insert(k, (id, start));
                        }
                        entries.push((id, start, crc));
                    }
                    Err(e) => {
                        fail = e;
                        later.push((start, stop));
                    }
                }
            }
            if later.len() == todo.len() {
                self.packs.pop();
                return Err(format!("pachet: {} (baza unei delte lipseste)", fail));
            }
            todo = later;
        }
        let name = Id::from_slice(&sum).ok_or("pachet taiat")?.hex();
        let dir = join(&self.git, "objects/pack");
        self.fs.mkdir(&join(&self.git, "objects"))?;
        self.fs.mkdir(&dir)?;
        let idx = idx_bytes(&mut entries, &sum);
        let r = self
            .fs
            .write(&join(&dir, &format!("pack-{}.pack", name)), &self.packs[p].data)
            .and_then(|_| self.fs.write(&join(&dir, &format!("pack-{}.idx", name)), &idx));
        if let Err(e) = r {
            self.packs.pop();
            return Err(e);
        }
        Ok(count)
    }

    /// Whether `a` is `b` or one of its ancestors.
    pub fn is_ancestor(&self, a: &Id, b: &Id) -> Result<bool, String> {
        let mut seen = BTreeSet::new();
        let mut stack = alloc::vec![*b];
        while let Some(c) = stack.pop() {
            if c == *a {
                return Ok(true);
            }
            if !seen.insert(c) {
                continue;
            }
            if seen.len() > 1_000_000 {
                return Err("istorie prea lunga".into());
            }
            stack.extend(self.commit(&c)?.parents);
        }
        Ok(false)
    }

    /// Up to `n` commits, newest tips first (for the `have` lines).
    fn recent_commits(&self, tips: &[Id], n: usize) -> Vec<Id> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let mut queue: alloc::collections::VecDeque<Id> = tips.iter().copied().collect();
        while let Some(c) = queue.pop_front() {
            if out.len() >= n {
                break;
            }
            if !seen.insert(c) || !self.has(&c) {
                continue;
            }
            out.push(c);
            if let Ok(cm) = self.commit(&c) {
                queue.extend(cm.parents);
            }
        }
        out
    }

    /// Every tree and blob under the tree `id` into `out`.
    fn tree_objects(&self, id: &Id, out: &mut BTreeSet<Id>, depth: u32) -> Result<(), String> {
        if depth > 64 || !out.insert(*id) {
            return Ok(());
        }
        for e in self.tree(id)? {
            match e.mode {
                MODE_DIR => self.tree_objects(&e.id, out, depth + 1)?,
                MODE_GITLINK => {}
                _ => {
                    out.insert(e.id);
                }
            }
        }
        Ok(())
    }

    /// The objects a server that has the commits `known` (and their history) lacks to get `new`: (kind, data) of each,
    /// and the number of commits among them.
    pub fn objects_for(&self, new: &Id, known: &[Id]) -> Result<(Vec<(Kind, Vec<u8>)>, usize), String> {
        let mut old = BTreeSet::new();
        let mut stack: Vec<Id> = known.iter().copied().filter(|k| self.has(k)).collect();
        while let Some(c) = stack.pop() {
            if old.insert(c) {
                stack.extend(self.commit(&c)?.parents);
            }
        }
        let mut commits = Vec::new();
        let mut seen = BTreeSet::new();
        let mut excluded = BTreeSet::new();
        let mut stack = alloc::vec![*new];
        while let Some(c) = stack.pop() {
            if old.contains(&c) {
                let t = self.commit(&c)?.tree;
                self.tree_objects(&t, &mut excluded, 0)?;
                continue;
            }
            if !seen.insert(c) {
                continue;
            }
            let cm = self.commit(&c)?;
            stack.extend(cm.parents.iter().copied());
            commits.push((c, cm.tree));
        }
        let mut out = Vec::new();
        let mut sent = excluded;
        for (c, tree) in &commits {
            out.push((Kind::Commit, self.read(c)?.1));
            let mut stack = alloc::vec![*tree];
            while let Some(t) = stack.pop() {
                if !sent.insert(t) {
                    continue;
                }
                let (k, d) = self.read(&t)?;
                if k != Kind::Tree {
                    return Err(format!("{} nu e un arbore", t.short()));
                }
                for e in parse_tree(&d)? {
                    match e.mode {
                        MODE_DIR => stack.push(e.id),
                        MODE_GITLINK => {}
                        _ => {
                            if sent.insert(e.id) {
                                out.push((Kind::Blob, self.read(&e.id)?.1));
                            }
                        }
                    }
                }
                out.push((Kind::Tree, d));
            }
        }
        Ok((out, commits.len()))
    }

    /// Makes the work tree and the index those of commit `to`, coming from `from` (None: an empty work tree, after
    /// clone). Files of `from` missing from `to` are removed. Returns how many files were written.
    pub fn checkout(&mut self, from: Option<&Id>, to: &Id) -> Result<usize, String> {
        let old = match from {
            Some(f) => {
                let t = self.commit(f)?.tree;
                self.flatten(&t)?
            }
            None => BTreeMap::new(),
        };
        let t = self.commit(to)?.tree;
        let new = self.flatten(&t)?;
        // Nothing untracked may be lost: a file that would be written over must already hold the same bytes.
        for (p, (mode, id)) in &new {
            if old.contains_key(p) || *mode == MODE_GITLINK {
                continue;
            }
            if let Some(d) = self.read_work(p) {
                if object_id(Kind::Blob, &d) != *id {
                    return Err(format!("{} exista deja (nesalvat in Git) si ar fi scris peste el", p));
                }
            }
        }
        for p in old.keys() {
            if !new.contains_key(p) {
                let w = self.work_path(p);
                let _ = self.fs.remove(&w);
            }
        }
        let mut written = 0;
        let mut index = Vec::new();
        for (p, (mode, id)) in &new {
            if *mode == MODE_GITLINK {
                index.push(Entry::new(p, *mode, 0, *id));
                continue;
            }
            let (_, data) = self.read(id)?;
            let same = old.get(p) == Some(&(*mode, *id)) && self.read_work(p).is_some_and(|d| object_id(Kind::Blob, &d) == *id);
            if !same {
                let mut at = self.work.clone();
                let parts: Vec<&str> = p.split('/').collect();
                for part in &parts[..parts.len() - 1] {
                    at = join(&at, part);
                    self.fs.mkdir(&at)?;
                }
                let w = self.work_path(p);
                self.fs.write(&w, &data)?;
                written += 1;
            }
            index.push(Entry::new(p, *mode, data.len(), *id));
        }
        self.write_index(&index)?;
        Ok(written)
    }
}

/// Asks the server for `wants` (we have `haves`) and keeps the pack. Returns the number of objects received.
fn fetch_pack<F: Fs, T: Transport>(repo: &mut Repo<F>, t: &mut T, caps: &str, wants: &[Id], haves: &[Id]) -> Result<usize, String> {
    if wants.is_empty() {
        return Ok(0);
    }
    let band = has_cap(caps, "side-band-64k");
    let mut want_caps = String::new();
    for c in ["side-band-64k", "ofs-delta", "no-progress"] {
        if has_cap(caps, c) {
            want_caps.push(' ');
            want_caps.push_str(c);
        }
    }
    want_caps.push(' ');
    want_caps.push_str(AGENT);
    let mut body = Vec::new();
    for (k, w) in wants.iter().enumerate() {
        let line = if k == 0 { format!("want {}{}\n", w.hex(), want_caps) } else { format!("want {}\n", w.hex()) };
        body.extend_from_slice(&pkt(line.as_bytes()));
    }
    body.extend_from_slice(b"0000");
    for h in haves {
        body.extend_from_slice(&pkt(format!("have {}\n", h.hex()).as_bytes()));
    }
    body.extend_from_slice(&pkt(b"done\n"));
    let answer = t.rpc("git-upload-pack", &body)?;
    let pack = if band {
        demux(&answer)?
    } else {
        // Without side-band: the ACK / NAK lines, then the raw pack.
        let at = answer.windows(4).position(|w| w == b"PACK").ok_or("raspunsul nu are pachet")?;
        answer[at..].to_vec()
    };
    repo.store_pack(pack)
}

/// `git clone <url> <folder>`: a new repository with the remote's branches, its default branch checked out.
pub fn clone<F: Fs, T: Transport>(fs: F, t: &mut T, url: &str, dir: &str) -> Result<String, String> {
    if fs.list(dir).is_some_and(|l| !l.is_empty()) {
        return Err(format!("{} exista si nu e gol", dir));
    }
    let advert = t.info_refs("git-upload-pack")?;
    let (refs, caps) = parse_advert(&advert, "git-upload-pack")?;
    let mut repo = Repo::init(fs, dir)?;
    let cfg = format!(
        "[core]\n\trepositoryformatversion = 0\n\tfilemode = false\n\tbare = false\n[remote \"origin\"]\n\turl = {}\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n",
        url
    );
    repo.fs.write(&join(&repo.git, "config"), cfg.as_bytes())?;
    let heads: Vec<(String, Id)> = refs.iter().filter(|(n, _)| n.starts_with("refs/heads/") && valid_branch(&n[11..])).cloned().collect();
    if heads.is_empty() {
        return Ok(format!("clonat {} in {}: depozitul e gol (ramura main, fara commit)\n", url, dir));
    }
    let mut wants: Vec<Id> = heads.iter().map(|(_, id)| *id).collect();
    wants.sort();
    wants.dedup();
    let n = fetch_pack(&mut repo, t, &caps, &wants, &[])?;
    for (name, id) in &heads {
        repo.write_ref(&format!("refs/remotes/origin/{}", &name[11..]), id)?;
    }
    // The default branch: the server's HEAD (symref=HEAD:refs/heads/x), else main, else the first one.
    let def = caps
        .split(' ')
        .find_map(|c| c.strip_prefix("symref=HEAD:refs/heads/"))
        .map(|s| s.to_string())
        .filter(|b| heads.iter().any(|(n, _)| n[11..] == **b))
        .or_else(|| heads.iter().find(|(n, _)| n == "refs/heads/main").map(|_| "main".to_string()))
        .unwrap_or_else(|| heads[0].0[11..].to_string());
    let id = heads.iter().find(|(n, _)| n[11..] == *def).map(|(_, id)| *id).ok_or("ramura implicita lipseste")?;
    repo.fs.write(&join(&repo.git, "refs/remotes/origin/HEAD"), format!("ref: refs/remotes/origin/{}\n", def).as_bytes())?;
    repo.write_ref(&format!("refs/heads/{}", def), &id)?;
    repo.fs.write(&join(&repo.git, "HEAD"), format!("ref: refs/heads/{}\n", def).as_bytes())?;
    let mut cfg = cfg;
    cfg.push_str(&format!("[branch \"{}\"]\n\tremote = origin\n\tmerge = refs/heads/{}\n", def, def));
    repo.fs.write(&join(&repo.git, "config"), cfg.as_bytes())?;
    let files = repo.checkout(None, &id)?;
    Ok(format!("clonat {} in {}: {} obiecte, {} ramuri, ramura {} la {}, {} fisiere\n", url, dir, n, heads.len(), def, id.short(), files))
}

/// `git fetch`: the remote branches into `refs/remotes/origin/`. Returns the text and the remote's branches.
pub fn fetch<F: Fs, T: Transport>(repo: &mut Repo<F>, t: &mut T) -> Result<(String, Vec<(String, Id)>), String> {
    let advert = t.info_refs("git-upload-pack")?;
    let (refs, caps) = parse_advert(&advert, "git-upload-pack")?;
    let heads: Vec<(String, Id)> =
        refs.into_iter().filter(|(n, _)| n.starts_with("refs/heads/") && valid_branch(&n[11..])).map(|(n, id)| (n[11..].to_string(), id)).collect();
    let mut wants: Vec<Id> = heads.iter().map(|(_, id)| *id).filter(|id| !repo.has(id)).collect();
    wants.sort();
    wants.dedup();
    let mut tips: Vec<Id> = repo.branches().into_iter().map(|(_, id)| id).collect();
    for (b, _) in &heads {
        if let Some(id) = repo.resolve(&format!("refs/remotes/origin/{}", b)) {
            tips.push(id);
        }
    }
    let haves = repo.recent_commits(&tips, 256);
    let n = fetch_pack(repo, t, &caps, &wants, &haves)?;
    let mut out = String::new();
    for (b, id) in &heads {
        let name = format!("refs/remotes/origin/{}", b);
        let old = repo.resolve(&name);
        if old != Some(*id) {
            repo.write_ref(&name, id)?;
            match old {
                Some(o) => out.push_str(&format!("  {}..{}  origin/{}\n", o.short(), id.short(), b)),
                None => out.push_str(&format!("  [nou]  origin/{} la {}\n", b, id.short())),
            }
        }
    }
    if out.is_empty() {
        out.push_str("nimic nou pe origin\n");
    } else {
        out = format!("luat de pe origin: {} obiecte\n{}", n, out);
    }
    Ok((out, heads))
}

/// `git pull`: fetch, then the current branch moved forward to its remote branch (fast-forward only).
pub fn pull<F: Fs, T: Transport>(repo: &mut Repo<F>, t: &mut T) -> Result<(i32, String), String> {
    let (branch, local) = match repo.head()? {
        Head::Branch(r, id) => (r.trim_start_matches("refs/heads/").to_string(), id),
        Head::Detached(_) => return Ok((1, "git pull: HEAD detasat; treci pe o ramura intai\n".into())),
    };
    let (mut out, heads) = fetch(repo, t)?;
    let Some(remote) = heads.iter().find(|(b, _)| *b == branch).map(|(_, id)| *id) else {
        out.push_str(&format!("ramura {} nu exista pe origin (nimic de luat)\n", branch));
        return Ok((0, out));
    };
    let Some(local) = local else {
        repo.write_ref(&format!("refs/heads/{}", branch), &remote)?;
        let n = repo.checkout(None, &remote)?;
        out.push_str(&format!("{}: luat de pe origin la {} ({} fisiere)\n", branch, remote.short(), n));
        return Ok((0, out));
    };
    if local == remote {
        out.push_str(&format!("{}: deja la zi ({})\n", branch, local.short()));
        return Ok((0, out));
    }
    if !repo.is_ancestor(&local, &remote)? {
        if repo.is_ancestor(&remote, &local)? {
            out.push_str(&format!("{}: esti inaintea originii ({} fata de {}); nimic de luat\n", branch, local.short(), remote.short()));
            return Ok((0, out));
        }
        out.push_str(&format!(
            "git pull: REFUZAT: ramura {} s-a despartit de origin/{} ({} si {}); uneste-le pe TUF / Windows\n",
            branch,
            branch,
            local.short(),
            remote.short()
        ));
        return Ok((1, out));
    }
    let (changed, _) = repo.status()?;
    if !changed.is_empty() {
        out.push_str(&format!(
            "git pull: REFUZAT: {} fisiere schimbate si nesalvate (fa commit intai): {}\n",
            changed.len(),
            changed.iter().take(5).map(|(_, _, p)| p.as_str()).collect::<Vec<_>>().join(", ")
        ));
        return Ok((1, out));
    }
    let n = repo.checkout(Some(&local), &remote)?;
    repo.write_ref(&format!("refs/heads/{}", branch), &remote)?;
    out.push_str(&format!("{}: {}..{} inainte (fast-forward), {} fisiere scrise\n", branch, local.short(), remote.short(), n));
    Ok((0, out))
}

/// `git push [branch] [--da]`: one allowed branch, never force. Without `--da` only says what it would send.
pub fn push<F: Fs, T: Transport>(repo: &mut Repo<F>, t: &mut T, rest: &[&str], policy: &PushPolicy, url: &str) -> Result<(i32, String), String> {
    let confirmed = rest.contains(&"--da");
    if rest.iter().any(|a| a.starts_with("-") && *a != "--da") {
        return Ok((2, "git push: doar `git push [ramura] [--da]` (fara force, fara alte optiuni)\n".into()));
    }
    let branch = match rest.iter().find(|a| !a.starts_with('-')) {
        Some(b) => b.trim_start_matches("refs/heads/").to_string(),
        None => match repo.head()? {
            Head::Branch(r, _) => r.trim_start_matches("refs/heads/").to_string(),
            Head::Detached(_) => return Ok((1, "git push: HEAD detasat; spune ramura\n".into())),
        },
    };
    if branch == "main" || branch == "master" || !valid_branch(&branch) {
        return Ok((1, format!("git push: REFUZAT: ramura {} nu se trimite din OS (niciodata main / master)\n", branch)));
    }
    if !branch_allowed(&policy.branches, &branch) {
        return Ok((1, format!("git push: REFUZAT: ramura {} nu e in lista permisa ({})\n", branch, policy.branches.join(" "))));
    }
    if !policy.repos.iter().any(|p| !p.is_empty() && url.starts_with(p.as_str())) {
        return Ok((1, format!("git push: REFUZAT: depozitul {} nu e in lista permisa\n", url)));
    }
    let new = repo.resolve(&format!("refs/heads/{}", branch)).ok_or_else(|| format!("ramura {} nu exista aici", branch))?;
    let advert = t.info_refs("git-receive-pack")?;
    let (refs, caps) = parse_advert(&advert, "git-receive-pack")?;
    let target = format!("refs/heads/{}", branch);
    let old = refs.iter().find(|(n, _)| *n == target).map(|(_, id)| *id).unwrap_or(ZERO);
    if old == new {
        return Ok((0, format!("{}: nimic de trimis (origin are deja {})\n", branch, new.short())));
    }
    if old != ZERO {
        if !repo.has(&old) {
            return Ok((1, format!("git push: REFUZAT: origin/{} are commit-uri pe care nu le ai ({}); fa intai git pull\n", branch, old.short())));
        }
        if !repo.is_ancestor(&old, &new)? {
            return Ok((1, format!("git push: REFUZAT: {} nu porneste din origin/{} ({}); fara force: ia intai (git pull)\n", branch, branch, old.short())));
        }
    }
    let known: Vec<Id> = refs.iter().map(|(_, id)| *id).collect();
    let (objects, commits) = repo.objects_for(&new, &known)?;
    let what = format!(
        "{} -> origin {}: {} commit-uri, {} obiecte ({} -> {})",
        branch,
        if old == ZERO { "(ramura noua)" } else { "" },
        commits,
        objects.len(),
        if old == ZERO { "nimic".to_string() } else { old.short() },
        new.short()
    );
    if !confirmed {
        return Ok((1, format!("git push: as trimite {}\nRepeta cu --da ca sa trimit.\n", what)));
    }
    let band = has_cap(&caps, "side-band-64k");
    let mut c = String::from("report-status");
    if band {
        c.push_str(" side-band-64k");
    }
    c.push(' ');
    c.push_str(AGENT);
    let mut body = pkt(format!("{} {} {}\0{}\n", old.hex(), new.hex(), target, c).as_bytes());
    body.extend_from_slice(b"0000");
    body.extend_from_slice(&pack_bytes(&objects));
    let answer = t.rpc("git-receive-pack", &body)?;
    let report = if band { demux(&answer)? } else { answer };
    let mut unpack_ok = false;
    let mut result = None;
    for l in pkts(&report)?.into_iter().flatten() {
        let s = String::from_utf8_lossy(l).trim_end().to_string();
        if s == "unpack ok" {
            unpack_ok = true;
        } else if let Some(r) = s.strip_prefix("ok ") {
            if r == target {
                result = Some(Ok(()));
            }
        } else if let Some(r) = s.strip_prefix("ng ") {
            let (name, why) = r.split_once(' ').unwrap_or((r, ""));
            if name == target {
                result = Some(Err(why.to_string()));
            }
        } else if let Some(r) = s.strip_prefix("unpack ") {
            return Ok((2, format!("git push: serverul nu a primit pachetul: {}\n", r)));
        }
    }
    match (unpack_ok, result) {
        (true, Some(Ok(()))) => {
            repo.write_ref(&format!("refs/remotes/origin/{}", branch), &new)?;
            Ok((0, format!("trimis {}\n", what)))
        }
        (_, Some(Err(why))) => Ok((1, format!("git push: REFUZAT de server: {}\n", why))),
        _ => Ok((2, "git push: raspunsul serverului nu confirma ramura\n".into())),
    }
}

/// The network commands: `clone <url> <folder>`, `fetch`, `pull`, `push [ramura] [--da]`. `connect` opens the
/// transport for an address. `dir` = the repository (or, for clone, ignored: the folder is the second argument).
pub fn net_command<F: Fs, T: Transport>(
    fs: F,
    dir: &str,
    args: &[&str],
    connect: &mut dyn FnMut(&str) -> Result<T, String>,
    policy: &PushPolicy,
) -> (i32, String) {
    let r = (|| -> Result<(i32, String), String> {
        match args.first().copied() {
            Some("clone") => {
                let (Some(url), Some(target)) = (args.get(1), args.get(2)) else {
                    return Ok((2, "git clone <adresa https> <dosar>\n".into()));
                };
                if !url.starts_with("https://") {
                    return Ok((2, "git clone: doar adrese https://\n".into()));
                }
                let mut t = connect(url)?;
                clone(fs, &mut t, url, target).map(|s| (0, s))
            }
            Some(cmd @ ("fetch" | "pull" | "push")) => {
                let mut repo = Repo::open(fs, dir)?;
                let url = repo.remote_url().ok_or("depozitul nu are origin (remote \"origin\" in .git/config)")?;
                if !url.starts_with("https://") {
                    return Ok((2, format!("git {}: doar adrese https:// (origin = {})\n", cmd, url)));
                }
                let mut t = connect(&url)?;
                match cmd {
                    "fetch" => fetch(&mut repo, &mut t).map(|(s, _)| (0, s)),
                    "pull" => pull(&mut repo, &mut t),
                    _ => push(&mut repo, &mut t, &args[1..], policy, &url),
                }
            }
            _ => Ok((2, USAGE.to_string())),
        }
    })();
    r.unwrap_or_else(|e| (2, format!("git: {}\n", e)))
}
