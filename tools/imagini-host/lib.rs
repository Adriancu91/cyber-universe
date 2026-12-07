//! The OS's picture decoders (user/src/*.rs, `no_std` + `alloc`), compiled for the host so `cargo test` can check them
//! against pictures made by PIL (`fa-imagini.py`): the same files, PIL's pixels as the reference.
extern crate alloc;

#[path = "../../user/src/png.rs"]
#[allow(dead_code)]
pub mod png;
#[path = "../../user/src/jpeg.rs"]
#[allow(dead_code)]
pub mod jpeg;
#[path = "../../user/src/gif.rs"]
#[allow(dead_code)]
pub mod gif;
#[path = "../../user/src/webp.rs"]
#[allow(dead_code)]
pub mod webp;
