//! P6-TUF-86: the part of Rust's `std` that the K.G.B. crates (`kgb-store`, later `kgb-core`) use, written over the
//! Cyber Universe OS system calls (`cyber_user`). A crate links it as `extern crate cyber_std as std;` (see
//! `office/kgb/PATCH.md`), so paths like `std::fs::File` or `std::io::Write` in its code stay unchanged.
//! Only what the compiler asked for is here; each piece has a check in `kgb-proba` (scenario `kgb`).
#![no_std]

extern crate alloc;

pub use alloc::{borrow, boxed, fmt, format, rc, slice, str, string, vec};
pub use core::{
    any, array, ascii, cell, char, clone, cmp, convert, default, error, f32, f64, future, hint, iter, marker, mem,
    num, ops, option, pin, primitive, ptr, result, task,
};
pub use core::{assert, assert_eq, assert_ne, debug_assert, debug_assert_eq, matches, todo, unimplemented,
    unreachable, write, writeln};

pub mod collections;
pub mod env;
pub mod ffi;
pub mod fs;
pub mod hash;
pub mod io;
pub mod panic;
pub mod path;
pub mod sync;
pub mod thread;
pub mod time;
pub mod uuid_now;

/// What every module of a crate built on `cyber_std` sees without importing it (`#[prelude_import]`).
pub mod prelude {
    pub mod rust_2024 {
        pub use alloc::borrow::ToOwned;
        pub use alloc::boxed::Box;
        pub use alloc::string::{String, ToString};
        pub use alloc::vec::Vec;
        pub use alloc::{format, vec};
        pub use core::prelude::rust_2024::*;
        pub use crate::uuid_now::UuidNow as _;
    }
    pub use rust_2024 as v1;
    pub use rust_2024 as rust_2021;
}

/// Prints a line on the program's console (the same as `cyber_user::println!`).
#[macro_export]
macro_rules! println {
    ($($t:tt)*) => { $crate::__print(format_args!($($t)*), true) };
}
#[macro_export]
macro_rules! eprintln {
    ($($t:tt)*) => { $crate::__print(format_args!($($t)*), true) };
}
#[macro_export]
macro_rules! print {
    ($($t:tt)*) => { $crate::__print(format_args!($($t)*), false) };
}
#[macro_export]
macro_rules! eprint {
    ($($t:tt)*) => { $crate::__print(format_args!($($t)*), false) };
}

#[doc(hidden)]
pub fn __print(args: core::fmt::Arguments, line: bool) {
    let mut s = alloc::fmt::format(args);
    if line {
        s.push('\n');
    }
    cyber_user::write(1, s.as_bytes());
}

/// getrandom's "custom" backend: random bytes from the kernel (SYS_RANDOM, at most 4096 per call).
#[unsafe(no_mangle)]
unsafe extern "Rust" fn __getrandom_v03_custom(dest: *mut u8, len: usize) -> Result<(), getrandom::Error> {
    // SAFETY: getrandom passes a writable buffer of `len` bytes that it owns for this call.
    let buf = unsafe { core::slice::from_raw_parts_mut(dest, len) };
    for part in buf.chunks_mut(4096) {
        if !cyber_user::random(part) {
            return Err(getrandom::Error::UNSUPPORTED);
        }
    }
    Ok(())
}
