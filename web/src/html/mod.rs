//! HTML: the tokenizer and the tree builder of the WHATWG HTML standard.

pub mod entities;
pub mod tokenizer;
pub mod tree;

pub use tree::{Options, parse, parse_fragment};
