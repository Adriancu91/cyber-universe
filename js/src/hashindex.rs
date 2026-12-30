//! A hash index: entry numbers by the hash of their key (open addressing, linear probing). The entries and their
//! keys live outside, in insertion order; this only finds them. Used by objects with many properties and by the
//! keyed collections.

use alloc::vec;
use alloc::vec::Vec;

const FREE: u32 = 0;
const GONE: u32 = u32::MAX;

#[derive(Clone, Debug, Default)]
pub struct HashIndex {
    /// (hash, entry number + 1); the length is 0 or a power of two.
    table: Vec<(u32, u32)>,
    /// Places not free (live or gone).
    used: usize,
}

impl HashIndex {
    /// The entry with this hash for which `same` holds.
    #[inline]
    pub fn find(&self, hash: u32, mut same: impl FnMut(usize) -> bool) -> Option<usize> {
        let mask = self.table.len().checked_sub(1)?;
        let mut i = hash as usize & mask;
        loop {
            match self.table.get(i) {
                Some(&(h, n)) if n != FREE => {
                    if h == hash && n != GONE && same(n as usize - 1) {
                        return Some(n as usize - 1);
                    }
                }
                _ => return None,
            }
            i = (i + 1) & mask;
        }
    }

    /// Adds entry `n`, not in the index yet.
    pub fn insert(&mut self, hash: u32, n: usize) {
        if (self.used + 1) * 4 > self.table.len() * 3 {
            self.grow();
        }
        self.put(hash, n as u32 + 1);
    }

    fn put(&mut self, hash: u32, n: u32) {
        let mask = self.table.len() - 1;
        let mut i = hash as usize & mask;
        while self.table[i].1 != FREE {
            i = (i + 1) & mask;
        }
        self.table[i] = (hash, n);
        self.used += 1;
    }

    /// Room for `n` entries in all without growing: only when empty (a table in use grows as it is).
    pub fn reserve(&mut self, n: usize) {
        if self.table.is_empty() && n > 0 {
            let size = (n.saturating_mul(4) / 3 + 2).next_power_of_two().max(16);
            self.table = vec![(0, FREE); size];
        }
    }

    fn grow(&mut self) {
        let live = self.table.iter().filter(|(_, n)| *n != FREE && *n != GONE).count();
        let size = ((live + 1) * 2).next_power_of_two().max(16);
        let old = core::mem::replace(&mut self.table, vec![(0, FREE); size]);
        self.used = 0;
        for (h, n) in old {
            if n != FREE && n != GONE {
                self.put(h, n);
            }
        }
    }

    /// Takes entry `n` out.
    pub fn remove(&mut self, hash: u32, n: usize) {
        let Some(mask) = self.table.len().checked_sub(1) else { return };
        let mut i = hash as usize & mask;
        while self.table[i].1 != FREE {
            if self.table[i] == (hash, n as u32 + 1) {
                self.table[i].1 = GONE;
                return;
            }
            i = (i + 1) & mask;
        }
    }

    pub fn clear(&mut self) {
        self.table.clear();
        self.used = 0;
    }
}

/// Mixes the bits of a number into a hash.
#[inline]
pub fn mix(x: u64) -> u32 {
    let h = x.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (h >> 32) as u32
}

/// The hash of a name.
pub fn name_hash(name: &str) -> u32 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in name.as_bytes() {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    mix(h)
}

/// Is a name in a growing list? The list is not read again each time: it is asked for every name of a program.
#[derive(Clone, Debug, Default)]
pub struct Names {
    index: HashIndex,
    known: usize,
}

impl Names {
    /// `at(i)` = the name number `i` of the `len` that there are now; the list only grows.
    pub fn has<'a>(&mut self, len: usize, at: impl Fn(usize) -> &'a str, name: &str) -> bool {
        if len < 12 {
            return (0..len).any(|i| at(i) == name);
        }
        if self.known > len {
            *self = Names::default();
        }
        while self.known < len {
            let i = self.known;
            self.index.insert(name_hash(at(i)), i);
            self.known += 1;
        }
        self.index.find(name_hash(name), |i| at(i) == name).is_some()
    }
}
