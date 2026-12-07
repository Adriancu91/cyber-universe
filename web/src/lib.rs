//! Cyber Universe's own web engine (P6-TUF-92, the browser's step N1): HTML5 parsing as the WHATWG standard says,
//! the DOM, CSS, the cascade, layout, fonts and painting. `no_std` + `alloc`, no dependencies; tested on the host with `cargo test`.
#![no_std]

extern crate alloc;

pub mod bidi;
pub mod css;
pub mod dataurl;
pub mod dom;
pub mod font;
pub mod html;
pub mod layout;
pub mod paint;
pub mod style;
pub mod svg;
