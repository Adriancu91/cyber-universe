//! What the engine already said in a run of `kronos --note-ec1` that was cut (EC1-3): the notes take hours on the processor and
//! the report is written only at the end, so a power cut or the safety clock of a list used to lose all of them.
//!
//! The notes ask the engine the same things in the same order every time, so the journal is just its results in that order:
//! 16 bytes each (the value, then a check over the question and the value). A second run with the same command takes them from
//! here and starts to calculate where they end. Every run writes its own file next to the report and changes none of the
//! others: `<raport>.<8 hex>-<n>.partial`, the hex from the sums of the model, the manifest and the word list. A file says from which
//! result it goes on. They are removed once the report is written. They hold answers (as token ids): like the report, they
//! stay on the disk and are not published.

use alloc::{string::String, vec::Vec};

use super::read_all;
use cyber_crypto::{Digest, sha2::Sha256};
use cyber_user::println;

const MAGIC: &[u8; 8] = b"EC1RELU1";
/// Magic, the first result's number, 16 bytes of the key.
const HEADER: usize = 32;
const RECORD: usize = 16;
/// `error_text`: "nu mai e loc pe disc".
const E_NO_SPACE: i64 = -10;
/// How much work a cut run can lose, about.
const FLUSH_MS: u64 = 30_000;

/// What was asked: the next token after a window, or the nats of its last `n` tokens.
#[derive(Clone, Copy)]
pub enum Asked {
    Next,
    Nats(usize),
}

pub struct Journal {
    /// `<raport>.<8 hex>-`
    base: String,
    key: [u8; 16],
    /// The results of the runs before, (value, check).
    old: Vec<(u64, u64)>,
    /// How many of `old` were used.
    at: usize,
    /// All results so far, those of `old` too.
    count: u64,
    /// The highest number of a file that exists.
    files: u32,
    /// Results not written yet.
    waiting: Vec<u8>,
    /// This run's file: descriptor and name.
    own: Option<(i64, String)>,
    /// A write failed (the disk is full?): the notes go on without the journal.
    off: bool,
    last: u64,
}

impl Journal {
    /// The journal of the report `report`; `of` = everything the results depend on.
    pub fn open(report: &str, of: &[&str], now: u64) -> Journal {
        let mut sha = Sha256::new();
        for s in of {
            sha.update(s.as_bytes());
            sha.update(b"\n");
        }
        let sum = sha.finish();
        let mut key = [0u8; 16];
        key.copy_from_slice(&sum[..16]);
        let base = alloc::format!("{}.{:02x}{:02x}{:02x}{:02x}-", report, key[0], key[1], key[2], key[3]);
        let mut j = Journal { base, key, old: Vec::new(), at: 0, count: 0, files: 0, waiting: Vec::new(), own: None, off: false, last: now };
        while cyber_user::stat(&j.name(j.files + 1)) >= 0 {
            j.files += 1;
            let name = j.name(j.files);
            // One cut while it was made has no whole header: nothing in it.
            if let Ok(data) = read_all(&name) {
                j.take(data);
            }
        }
        if !j.old.is_empty() {
            println!("kronos: EC-1: reluare: {} rezultate ale motorului dintr-o rulare oprita, in {} fisiere {}*.partial", j.old.len(), j.files, j.base);
        }
        j
    }

    fn name(&self, n: u32) -> String {
        alloc::format!("{}{}.partial", self.base, n)
    }

    fn take(&mut self, data: &[u8]) {
        if data.len() < HEADER || &data[..8] != MAGIC || data[16..32] != self.key {
            return;
        }
        let from = u64_at(data, 8) as usize;
        if from > self.old.len() {
            return;
        }
        // Its run found the older results wrong from there on, or simply went on after them.
        self.old.truncate(from);
        self.old.extend(data[HEADER..].chunks_exact(RECORD).map(|r| (u64_at(r, 0), u64_at(r, 8))));
    }

    /// FNV-1a over the question, its place and the answer: finds results cut or damaged on the disk, not a forger.
    fn check(&self, place: u64, asked: Asked, window: &[u32], value: u64) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut eat = |v: u64| {
            for b in v.to_le_bytes() {
                h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
            }
        };
        eat(u64_at(&self.key, 0));
        eat(place);
        eat(match asked {
            Asked::Next => 0,
            Asked::Nats(n) => 1 + n as u64,
        });
        window.iter().for_each(|&id| eat(id as u64));
        eat(value);
        h
    }

    /// The result of a run before, if it has one for exactly this question.
    pub fn known(&mut self, asked: Asked, window: &[u32]) -> Option<u64> {
        let &(value, check) = self.old.get(self.at)?;
        if self.check(self.at as u64, asked, window, value) != check {
            println!("kronos: EC-1: reluare: rezultatul {} din {} nu se potriveste: de aici calculez din nou", self.at + 1, self.old.len());
            self.old.truncate(self.at);
            return None;
        }
        self.at += 1;
        self.count += 1;
        Some(value)
    }

    /// A result calculated now.
    pub fn add(&mut self, asked: Asked, window: &[u32], value: u64, now: u64) {
        let check = self.check(self.count, asked, window, value);
        self.count += 1;
        if self.off {
            return;
        }
        self.waiting.extend_from_slice(&value.to_le_bytes());
        self.waiting.extend_from_slice(&check.to_le_bytes());
        if now.saturating_sub(self.last) >= FLUSH_MS {
            self.flush(now);
        }
    }

    /// Writes what waits, down to the disk.
    pub fn flush(&mut self, now: u64) {
        self.last = now;
        if self.waiting.is_empty() || self.off {
            return;
        }
        if let Err(e) = self.write_out() {
            println!("kronos: EC-1: jurnalul de reluare: {}: notele merg mai departe fara el", cyber_user::error_text(e));
            self.off = true;
        }
        self.waiting.clear();
    }

    fn write_out(&mut self) -> Result<(), i64> {
        let ok = |r: i64| if r < 0 { Err(r) } else { Ok(r) };
        if self.own.is_none() {
            let name = self.name(self.files + 1);
            ok(cyber_user::create(&name, false))?;
            self.files += 1;
            let fd = ok(cyber_user::open(&name))?;
            let first = self.count - (self.waiting.len() / RECORD) as u64;
            let mut head = Vec::with_capacity(HEADER);
            head.extend_from_slice(MAGIC);
            head.extend_from_slice(&first.to_le_bytes());
            head.extend_from_slice(&self.key);
            self.own = Some((fd, name));
            whole(cyber_user::write(fd as u64, &head), HEADER)?;
        }
        if let Some((fd, name)) = &self.own {
            whole(cyber_user::write(*fd as u64, &self.waiting), self.waiting.len())?;
            ok(cyber_user::sync(name))?;
        }
        Ok(())
    }

    /// How many results came from runs before.
    pub fn resumed(&self) -> usize {
        self.at
    }

    /// The report is on the disk: the journal is not needed any more.
    pub fn remove(mut self) {
        if let Some((fd, _)) = self.own.take() {
            cyber_user::close(fd);
        }
        for n in 1..=self.files {
            let name = self.name(n);
            let r = cyber_user::remove(&name);
            if r < 0 {
                println!("kronos: EC-1: {} a ramas: {}", name, cyber_user::error_text(r));
            }
        }
    }
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    let mut v = [0u8; 8];
    v.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(v)
}

/// A write that took only a part means a full disk.
fn whole(written: i64, want: usize) -> Result<(), i64> {
    if written < 0 {
        Err(written)
    } else if written as usize != want {
        Err(E_NO_SPACE)
    } else {
        Ok(())
    }
}
