//! `Uuid::now_v7()`, which the uuid crate gives only with std (it reads `std::time::SystemTime`). Here it is a trait
//! function, in scope everywhere through the prelude, so `Uuid::now_v7()` in K.G.B.'s code works unchanged.
//! As in uuid: the time in milliseconds, then a counter (42 bits) that keeps ids made in the same millisecond in order,
//! then random bits.
use crate::sync::Mutex;
use crate::time::{SystemTime, UNIX_EPOCH};
use uuid::{Timestamp, Uuid};

pub trait UuidNow {
    fn now_v7() -> Uuid;
}

/// The last (millisecond, counter) handed out.
static LAST: Mutex<(u64, u128)> = Mutex::new((0, 0));

impl UuidNow for Uuid {
    fn now_v7() -> Uuid {
        let mut ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let mut last = LAST.lock().unwrap();
        let counter = if ms <= last.0 {
            ms = last.0;
            last.1 + 1
        } else {
            // A fresh millisecond: the counter starts at a random value below 2^41 (room to count up).
            let mut r = [0u8; 8];
            cyber_user::random(&mut r);
            (u64::from_le_bytes(r) >> 23) as u128
        };
        *last = (ms, counter);
        Uuid::new_v7(Timestamp::from_unix_time(ms / 1000, (ms % 1000) as u32 * 1_000_000, counter, 42))
    }
}
