//! `std::hash`: everything from `core::hash`, plus `DefaultHasher` (FNV-1a over 64 bits, written here; the same input
//! always gives the same number, as std promises within one program) and `RandomState` (hashbrown's random seeds).
pub use core::hash::*;
pub use hashbrown::DefaultHashBuilder as RandomState;

#[derive(Clone, Debug)]
pub struct DefaultHasher(u64);

impl DefaultHasher {
    pub const fn new() -> DefaultHasher {
        DefaultHasher(0xcbf2_9ce4_8422_2325)
    }
}
impl Default for DefaultHasher {
    fn default() -> DefaultHasher {
        DefaultHasher::new()
    }
}
impl Hasher for DefaultHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn finish(&self) -> u64 {
        self.0
    }
}
