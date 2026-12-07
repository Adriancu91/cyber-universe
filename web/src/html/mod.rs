//! HTML: the tokenizer and the tree builder of the WHATWG HTML standard.

pub mod entities;
pub mod tokenizer;
pub mod tree;

pub use tree::{Options, parse, parse_fragment};

use crate::dom::{Document, NodeId};

/// The address an `<img>` shows (HTML §4.8.4.3, simplified): inside a `<picture>`, the first earlier `<source>` with
/// a `srcset` whose `type` is a format we draw and whose `media` is empty or `all`; else the image's own `srcset`;
/// else its `src`. From a `srcset`, the `1x` candidate, else the first one.
pub fn image_url(doc: &Document, n: NodeId) -> Option<&str> {
    let e = doc.element(n)?;
    if let Some(p) = doc.parent(n)
        && doc.element(p).is_some_and(|pe| pe.name == "picture")
    {
        for &c in doc.children(p) {
            if c == n {
                break;
            }
            let Some(s) = doc.element(c).filter(|s| s.name == "source") else { continue };
            let media_ok = s.attr("media").is_none_or(|m| matches!(m.trim().to_ascii_lowercase().as_str(), "" | "all"));
            let type_ok = s.attr("type").is_none_or(|t| {
                matches!(t.trim().to_ascii_lowercase().as_str(), "image/png" | "image/jpeg" | "image/gif" | "image/svg+xml" | "image/bmp" | "image/webp")
            });
            if media_ok && type_ok && let Some(u) = s.attr("srcset").and_then(srcset_pick) {
                return Some(u);
            }
        }
    }
    e.attr("srcset").and_then(srcset_pick).or_else(|| e.attr("src").map(str::trim).filter(|s| !s.is_empty()))
}

/// The candidate of a `srcset` drawn at 1 device pixel per CSS pixel: `1x` (or no descriptor), else the first.
fn srcset_pick(set: &str) -> Option<&str> {
    let mut first = None;
    for cand in set.split(',') {
        let mut parts = cand.split_ascii_whitespace();
        let Some(url) = parts.next() else { continue };
        let desc = parts.next();
        if first.is_none() {
            first = Some(url);
        }
        if desc.is_none_or(|d| d == "1x") {
            return Some(url);
        }
    }
    first
}
