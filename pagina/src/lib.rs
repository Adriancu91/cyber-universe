//! cyber_pagina — the page seen from JavaScript: the DOM, events and the other objects a web page's scripts use,
//! on top of our own engine (`cyber_js`). `no_std` + `alloc`; no external dependencies. All rights reserved.
//!
//! ```text
//! scripts of the page → cyber_js → prelude (src/js/*.js: the rules of the standards) → bridge.rs → trait Pagina → the page
//! ```

#![no_std]

extern crate alloc;

pub mod arbore;
mod bridge;
pub mod brotli;
pub mod zstd;
pub mod cache;
pub mod cookies;
mod culoare;
mod desen;
pub mod encoding;
#[rustfmt::skip]
#[allow(long_running_const_eval)]
mod encoding_cjk;
mod encoding_tables;
mod asezare;
mod entity_table;
pub mod filme;
pub mod fonturi;
mod importmap;
pub mod curat;
pub mod ghicit;
pub mod html;
mod loading;
mod local;
pub mod selectors;
mod serialize;
pub mod media;
pub mod medii;
pub mod containere;
pub mod comprimare;
pub mod cripto;
mod sha2;
mod socoteli;
mod stil;
mod inlocuire;
pub mod sunet;
mod sunet_dec;
mod traseu;
pub mod tree;
mod unused;
pub mod url;
mod webgl;
pub mod xml;

pub use bridge::{Bridge, Heard, Opened, Page, prelude};
pub use cyber_js::{HostValue, JsError, Limits, Prelude};
pub use local::LocalData;
pub use tree::{Account, AccountAnswer, AccountWindow, AttrRef, Chosen, GivenFile, HistoryChange, Navigation, NewNode, Node, NodeKind, Pagina, ParserStop, Picker, Place, Question, Rect, Request, Resource, Response, Saying, Selected, SocketEvent, TextHighlight, TextShape, Voice, Whereabouts};
