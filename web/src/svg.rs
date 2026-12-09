//! SVG pictures (a subset of SVG 1.1 / SVG 2): the shapes (`rect`, `circle`, `ellipse`, `line`, `polyline`,
//! `polygon`, `path` with all its commands), groups, nested `svg`, `use`, transforms, `viewBox` and
//! `preserveAspectRatio`, solid fills and strokes with their opacities. Gradients, patterns, clipping, masks,
//! filters and text are not drawn yet.
//!
//! Written by us from the SVG specification (W3C): the path grammar (§9.3 / SVG 2 §9), the arc conversion from
//! endpoint to center form (SVG 1.1 Appendix F.6.5) and the viewBox mapping (§7.8). Shapes are flattened to straight
//! edges and filled by the font rasterizer (`font::raster::coverage`).

use crate::css::calc::sin_cos;
use crate::css::color::{self, Color, Rgba};
use crate::css::colorspace::{atan2, sqrt as sqrt64};
use crate::font::raster;
use alloc::{string::String, vec, vec::Vec};

/// A parsed SVG document.
#[derive(Clone, Debug)]
pub struct Svg {
    root: El,
}

#[derive(Clone, Debug, Default)]
struct El {
    name: String,
    attrs: Vec<(String, String)>,
    kids: Vec<El>,
    /// In an HTML page: the element's computed CSS style (its `transform` wins over the attribute).
    css: Option<alloc::rc::Rc<crate::style::ComputedStyle>>,
}

impl El {
    fn attr(&self, n: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str())
    }

    /// A presentation property: from the `style` attribute first, then the attribute of the same name.
    fn prop(&self, n: &str) -> Option<String> {
        // Inside a page the cascade already holds the style attribute, the style sheets and the presentation attributes.
        if let Some(css) = &self.css
            && crate::css::props::SVG_PROPS.contains(&n)
        {
            return css.svg_prop(n).map(String::from);
        }
        if let Some(style) = self.attr("style") {
            for decl in style.split(';') {
                if let Some((k, v)) = decl.split_once(':')
                    && k.trim().eq_ignore_ascii_case(n)
                {
                    let v = v.trim();
                    let v = v.strip_suffix("!important").unwrap_or(v).trim();
                    return Some(String::from(v));
                }
            }
        }
        self.attr(n).map(|v| String::from(v.trim()))
    }

    fn find_id(&self, id: &str) -> Option<&El> {
        if self.attr("id") == Some(id) {
            return Some(self);
        }
        self.kids.iter().find_map(|k| k.find_id(id))
    }
}

/// Whether `data` looks like an SVG document (the first tag is `<svg`, after any prolog and comments).
pub fn is_svg(data: &[u8]) -> bool {
    let head = &data[..data.len().min(4096)];
    let Ok(s) = core::str::from_utf8(head).or_else(|e| core::str::from_utf8(&head[..e.valid_up_to()])) else {
        return false;
    };
    let mut rest = s.trim_start_matches('\u{feff}');
    loop {
        rest = rest.trim_start();
        if let Some(r) = rest.strip_prefix("<?") {
            rest = r.split_once("?>").map_or("", |x| x.1);
        } else if let Some(r) = rest.strip_prefix("<!--") {
            rest = r.split_once("-->").map_or("", |x| x.1);
        } else if rest.starts_with("<!") {
            rest = rest.split_once('>').map_or("", |x| x.1);
        } else {
            let tag = rest.strip_prefix('<').unwrap_or("");
            let name: String = tag.chars().take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/').collect();
            return name == "svg" || name.ends_with(":svg");
        }
    }
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return String::from(s);
    }
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else { break };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => {
                if let Some(h) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
                    u32::from_str_radix(h, 16).ok().and_then(char::from_u32)
                } else if let Some(d) = ent.strip_prefix('#') {
                    d.parse().ok().and_then(char::from_u32)
                } else {
                    None
                }
            }
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A small XML reader: elements and attributes (text, comments, CDATA and the prolog are skipped).
fn parse_xml(s: &str) -> Option<El> {
    let mut stack: Vec<El> = Vec::new();
    let mut root: Option<El> = None;
    let mut i = 0;
    let attach = |stack: &mut Vec<El>, root: &mut Option<El>, e: El| match stack.last_mut() {
        Some(p) => p.kids.push(e),
        None => {
            if root.is_none() {
                *root = Some(e);
            }
        }
    };
    while i < s.len() {
        let Some(lt) = s[i..].find('<') else { break };
        i += lt;
        let rest = &s[i..];
        if rest.starts_with("<!--") {
            i += rest.find("-->").map_or(rest.len(), |e| e + 3);
        } else if rest.starts_with("<![CDATA[") {
            i += rest.find("]]>").map_or(rest.len(), |e| e + 3);
        } else if rest.starts_with("<!") {
            // A doctype, perhaps with an internal subset in brackets.
            let close = match (rest.find('['), rest.find('>')) {
                (Some(b), Some(g)) if b < g => rest.find("]>").map(|e| e + 2),
                (_, g) => g.map(|e| e + 1),
            };
            i += close.unwrap_or(rest.len());
        } else if rest.starts_with("<?") {
            i += rest.find("?>").map_or(rest.len(), |e| e + 2);
        } else if rest.starts_with("</") {
            i += rest.find('>').map_or(rest.len(), |e| e + 1);
            if let Some(e) = stack.pop() {
                attach(&mut stack, &mut root, e);
            }
        } else {
            let b = rest.as_bytes();
            let mut j = 1;
            while j < b.len() && !b[j].is_ascii_whitespace() && b[j] != b'>' && b[j] != b'/' {
                j += 1;
            }
            let qname = &rest[1..j];
            let name = String::from(qname.rsplit(':').next().unwrap_or(qname));
            let mut attrs = Vec::new();
            let mut self_close = false;
            loop {
                while j < b.len() && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j >= b.len() {
                    break;
                }
                if b[j] == b'>' {
                    j += 1;
                    break;
                }
                if b[j] == b'/' {
                    self_close = true;
                    j += 1;
                    continue;
                }
                let k0 = j;
                while j < b.len() && !b[j].is_ascii_whitespace() && b[j] != b'=' && b[j] != b'>' && b[j] != b'/' {
                    j += 1;
                }
                let key = String::from(&rest[k0..j]);
                while j < b.len() && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                let mut val = String::new();
                if j < b.len() && b[j] == b'=' {
                    j += 1;
                    while j < b.len() && b[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < b.len() && (b[j] == b'"' || b[j] == b'\'') {
                        let q = b[j];
                        let v0 = j + 1;
                        j = v0;
                        while j < b.len() && b[j] != q {
                            j += 1;
                        }
                        val = decode_entities(&rest[v0..j.min(rest.len())]);
                        j += 1;
                    } else {
                        let v0 = j;
                        while j < b.len() && !b[j].is_ascii_whitespace() && b[j] != b'>' {
                            j += 1;
                        }
                        val = decode_entities(&rest[v0..j]);
                    }
                }
                if !key.is_empty() {
                    attrs.push((key, val));
                }
            }
            i += j.min(rest.len()).max(1);
            let e = El { name, attrs, kids: Vec::new(), css: None };
            if self_close {
                attach(&mut stack, &mut root, e);
            } else {
                stack.push(e);
            }
        }
    }
    while let Some(e) = stack.pop() {
        attach(&mut stack, &mut root, e);
    }
    root.filter(|r| r.name == "svg")
}

/// Numbers in an attribute (separated by white space and commas; `1.5.5` is 1.5 then .5, `1-2` is 1 then -2).
fn numbers(s: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let mut p = NumReader { b: s.as_bytes(), i: 0 };
    while let Some(v) = p.next_num() {
        out.push(v);
    }
    out
}

struct NumReader<'a> {
    b: &'a [u8],
    i: usize,
}

impl NumReader<'_> {
    fn skip_sep(&mut self) {
        while self.i < self.b.len() && (self.b[self.i].is_ascii_whitespace() || self.b[self.i] == b',') {
            self.i += 1;
        }
    }

    fn next_num(&mut self) -> Option<f32> {
        self.skip_sep();
        let b = self.b;
        let start = self.i;
        let mut j = self.i;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let mut digits = false;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
            digits = true;
        }
        if j < b.len() && b[j] == b'.' {
            j += 1;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
                digits = true;
            }
        }
        if !digits {
            return None;
        }
        if j < b.len() && (b[j] == b'e' || b[j] == b'E') {
            let mut k = j + 1;
            if k < b.len() && (b[k] == b'+' || b[k] == b'-') {
                k += 1;
            }
            if k < b.len() && b[k].is_ascii_digit() {
                while k < b.len() && b[k].is_ascii_digit() {
                    k += 1;
                }
                j = k;
            }
        }
        self.i = j;
        core::str::from_utf8(&b[start..j]).ok()?.parse().ok()
    }

    /// An arc flag: a single 0 or 1 (it may touch the next number: `a1 1 0 00.5 1`).
    fn flag(&mut self) -> Option<bool> {
        self.skip_sep();
        let c = *self.b.get(self.i)?;
        self.i += 1;
        match c {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    }
}

/// A length in user units; `pct` is what 100% is.
fn length(s: &str, pct: f32, font: f32) -> Option<f32> {
    let s = s.trim();
    let split = s.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(s.len());
    // An exponent belongs to the number.
    let split = if s[split..].starts_with(['e', 'E']) && s[split + 1..].starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+') {
        s[split + 1..].find(|c: char| c.is_ascii_alphabetic() || c == '%').map_or(s.len(), |k| split + 1 + k)
    } else {
        split
    };
    let v: f32 = s[..split].trim().parse().ok()?;
    let k = match s[split..].trim().to_ascii_lowercase().as_str() {
        "" | "px" => 1.0,
        "%" => pct / 100.0,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "em" => font,
        "ex" => font / 2.0,
        _ => return None,
    };
    Some(v * k)
}

/// An affine matrix [a, b, c, d, e, f]: x' = a x + c y + e, y' = b x + d y + f.
type M = [f32; 6];
const ID: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `m` then `n` (n applied first).
fn mul(m: M, n: M) -> M {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

fn apply(m: &M, x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// The `transform` attribute (SVG 1.1 §7.6).
fn transform(s: &str) -> M {
    let mut m = ID;
    let mut rest = s;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().trim_start_matches(',').trim();
        let Some(close) = rest[open..].find(')') else { break };
        let a = numbers(&rest[open + 1..open + close]);
        rest = &rest[open + close + 1..];
        let deg = |v: f32| v * core::f32::consts::PI / 180.0;
        let t: M = match (name, a.as_slice()) {
            ("matrix", [a, b, c, d, e, f]) => [*a, *b, *c, *d, *e, *f],
            ("translate", [x]) => [1.0, 0.0, 0.0, 1.0, *x, 0.0],
            ("translate", [x, y]) => [1.0, 0.0, 0.0, 1.0, *x, *y],
            ("scale", [k]) => [*k, 0.0, 0.0, *k, 0.0, 0.0],
            ("scale", [x, y]) => [*x, 0.0, 0.0, *y, 0.0, 0.0],
            ("rotate", [r, rest @ ..]) => {
                let (s, c) = sin_cos(deg(*r));
                let rot = [c, s, -s, c, 0.0, 0.0];
                match rest {
                    [cx, cy] => mul(mul([1.0, 0.0, 0.0, 1.0, *cx, *cy], rot), [1.0, 0.0, 0.0, 1.0, -cx, -cy]),
                    _ => rot,
                }
            }
            ("skewX", [v]) => {
                let (s, c) = sin_cos(deg(*v));
                [1.0, 0.0, if c.abs() > 1e-6 { s / c } else { 0.0 }, 1.0, 0.0, 0.0]
            }
            ("skewY", [v]) => {
                let (s, c) = sin_cos(deg(*v));
                [1.0, if c.abs() > 1e-6 { s / c } else { 0.0 }, 0.0, 1.0, 0.0, 0.0]
            }
            _ => ID,
        };
        m = mul(m, t);
    }
    m
}

/// A path piece in user space.
#[derive(Clone, Copy, Debug)]
enum Seg {
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
}

/// One subpath: its start, pieces and whether it is closed.
#[derive(Clone, Debug, Default)]
struct Sub {
    start: (f32, f32),
    segs: Vec<Seg>,
    closed: bool,
}

#[derive(Default)]
struct PathB {
    subs: Vec<Sub>,
    cur: (f32, f32),
}

impl PathB {
    fn move_to(&mut self, x: f32, y: f32) {
        self.subs.push(Sub { start: (x, y), segs: Vec::new(), closed: false });
        self.cur = (x, y);
    }

    fn seg(&mut self, s: Seg) {
        if self.subs.is_empty() || self.subs.last().is_some_and(|l| l.closed) {
            let c = self.cur;
            self.move_to(c.0, c.1);
        }
        if let Some(l) = self.subs.last_mut() {
            l.segs.push(s);
        }
        self.cur = match s {
            Seg::Line(x, y) | Seg::Quad(_, _, x, y) | Seg::Cubic(_, _, _, _, x, y) => (x, y),
        };
    }

    fn close(&mut self) {
        if let Some(l) = self.subs.last_mut()
            && !l.closed
        {
            l.closed = true;
            self.cur = l.start;
        }
    }

    /// An elliptical arc to (x, y) as cubic curves (SVG 1.1 F.6.5 – F.6.6).
    fn arc(&mut self, rx: f32, ry: f32, phi_deg: f32, large: bool, sweep: bool, x: f32, y: f32) {
        let (x1, y1) = self.cur;
        let (mut rx, mut ry) = (rx.abs() as f64, ry.abs() as f64);
        if (x1 == x && y1 == y) || rx == 0.0 || ry == 0.0 {
            if x1 != x || y1 != y {
                self.seg(Seg::Line(x, y));
            }
            return;
        }
        let (s, c) = sin_cos(phi_deg * core::f32::consts::PI / 180.0);
        let (sp, cp) = (s as f64, c as f64);
        let (dx, dy) = ((x1 - x) as f64 / 2.0, (y1 - y) as f64 / 2.0);
        let x1p = cp * dx + sp * dy;
        let y1p = -sp * dx + cp * dy;
        let lam = x1p * x1p / (rx * rx) + y1p * y1p / (ry * ry);
        if lam > 1.0 {
            let k = sqrt64(lam);
            rx *= k;
            ry *= k;
        }
        let num = (rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p).max(0.0);
        let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
        let mut co = if den > 0.0 { sqrt64(num / den) } else { 0.0 };
        if large == sweep {
            co = -co;
        }
        let cxp = co * rx * y1p / ry;
        let cyp = -co * ry * x1p / rx;
        let cx = cp * cxp - sp * cyp + (x1 + x) as f64 / 2.0;
        let cy = sp * cxp + cp * cyp + (y1 + y) as f64 / 2.0;
        let ang = |ux: f64, uy: f64, vx: f64, vy: f64| atan2(ux * vy - uy * vx, ux * vx + uy * vy);
        let ux = (x1p - cxp) / rx;
        let uy = (y1p - cyp) / ry;
        let vx = (-x1p - cxp) / rx;
        let vy = (-y1p - cyp) / ry;
        let theta1 = ang(1.0, 0.0, ux, uy);
        let mut dtheta = ang(ux, uy, vx, vy);
        let tau = 2.0 * core::f64::consts::PI;
        if !sweep && dtheta > 0.0 {
            dtheta -= tau;
        } else if sweep && dtheta < 0.0 {
            dtheta += tau;
        }
        // Pieces of at most a quarter turn, each a cubic with the usual 4/3·tan(θ/4) handles.
        let n = ((dtheta.abs() / (core::f64::consts::FRAC_PI_2)) + 0.999) as usize;
        let n = n.max(1);
        let step = dtheta / n as f64;
        let (st4, ct4) = sin_cos((step / 4.0) as f32);
        let k = 4.0 / 3.0 * (st4 / ct4) as f64;
        let point = |t: f64| {
            let (st, ct) = sin_cos(t as f32);
            let (st, ct) = (st as f64, ct as f64);
            let (ex, ey) = (rx * ct, ry * st);
            ((cp * ex - sp * ey + cx), (sp * ex + cp * ey + cy))
        };
        let deriv = |t: f64| {
            let (st, ct) = sin_cos(t as f32);
            let (st, ct) = (st as f64, ct as f64);
            let (ex, ey) = (-rx * st, ry * ct);
            (cp * ex - sp * ey, sp * ex + cp * ey)
        };
        let mut t = theta1;
        for i in 0..n {
            let t2 = t + step;
            let (p0, p3) = (point(t), if i + 1 == n { (x as f64, y as f64) } else { point(t2) });
            let (d0, d3) = (deriv(t), deriv(t2));
            let c1 = (p0.0 + k * d0.0, p0.1 + k * d0.1);
            let c2 = (p3.0 - k * d3.0, p3.1 - k * d3.1);
            self.seg(Seg::Cubic(c1.0 as f32, c1.1 as f32, c2.0 as f32, c2.1 as f32, p3.0 as f32, p3.1 as f32));
            t = t2;
        }
    }
}

/// Path data (the `d` attribute); an error stops the path where it is (SVG 2 §9.5.4).
fn path_data(d: &str) -> Vec<Sub> {
    let mut p = PathB::default();
    let mut r = NumReader { b: d.as_bytes(), i: 0 };
    let mut cmd = 0u8;
    // The last control point, for S and T.
    let mut last_c: Option<(f32, f32)> = None;
    let mut last_q: Option<(f32, f32)> = None;
    loop {
        r.skip_sep();
        if r.i >= r.b.len() {
            break;
        }
        let c = r.b[r.i];
        if c.is_ascii_alphabetic() {
            cmd = c;
            r.i += 1;
            if cmd == b'Z' || cmd == b'z' {
                p.close();
                last_c = None;
                last_q = None;
                continue;
            }
        } else if cmd == 0 {
            break;
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { p.cur } else { (0.0, 0.0) };
        let ok = (|| -> Option<()> {
            macro_rules! n {
                () => {
                    r.next_num()?
                };
            }
            match cmd.to_ascii_uppercase() {
                b'M' => {
                    let (x, y) = (n!() + ox, n!() + oy);
                    p.move_to(x, y);
                    // Later pairs are line-tos.
                    cmd = if rel { b'l' } else { b'L' };
                    last_c = None;
                    last_q = None;
                }
                b'L' => {
                    let (x, y) = (n!() + ox, n!() + oy);
                    p.seg(Seg::Line(x, y));
                    last_c = None;
                    last_q = None;
                }
                b'H' => {
                    let x = n!() + ox;
                    p.seg(Seg::Line(x, p.cur.1));
                    last_c = None;
                    last_q = None;
                }
                b'V' => {
                    let y = n!() + if rel { p.cur.1 } else { 0.0 };
                    p.seg(Seg::Line(p.cur.0, y));
                    last_c = None;
                    last_q = None;
                }
                b'C' => {
                    let v = [n!(), n!(), n!(), n!(), n!(), n!()];
                    let s = Seg::Cubic(v[0] + ox, v[1] + oy, v[2] + ox, v[3] + oy, v[4] + ox, v[5] + oy);
                    last_c = Some((v[2] + ox, v[3] + oy));
                    last_q = None;
                    p.seg(s);
                }
                b'S' => {
                    let v = [n!(), n!(), n!(), n!()];
                    let c1 = last_c.map_or(p.cur, |(cx, cy)| (2.0 * p.cur.0 - cx, 2.0 * p.cur.1 - cy));
                    let s = Seg::Cubic(c1.0, c1.1, v[0] + ox, v[1] + oy, v[2] + ox, v[3] + oy);
                    last_c = Some((v[0] + ox, v[1] + oy));
                    last_q = None;
                    p.seg(s);
                }
                b'Q' => {
                    let v = [n!(), n!(), n!(), n!()];
                    last_q = Some((v[0] + ox, v[1] + oy));
                    last_c = None;
                    p.seg(Seg::Quad(v[0] + ox, v[1] + oy, v[2] + ox, v[3] + oy));
                }
                b'T' => {
                    let v = [n!(), n!()];
                    let c = last_q.map_or(p.cur, |(cx, cy)| (2.0 * p.cur.0 - cx, 2.0 * p.cur.1 - cy));
                    last_q = Some(c);
                    last_c = None;
                    p.seg(Seg::Quad(c.0, c.1, v[0] + ox, v[1] + oy));
                }
                b'A' => {
                    let (rx, ry, phi) = (n!(), n!(), n!());
                    let (large, sweep) = (r.flag()?, r.flag()?);
                    let (x, y) = (r.next_num()? + ox, r.next_num()? + oy);
                    p.arc(rx, ry, phi, large, sweep, x, y);
                    last_c = None;
                    last_q = None;
                }
                _ => return None,
            }
            Some(())
        })();
        if ok.is_none() {
            break;
        }
    }
    p.subs
}

/// The inherited painting properties.
#[derive(Clone, Debug)]
struct St {
    fill: Option<PaintV>,
    stroke: Option<PaintV>,
    stroke_width: f32,
    /// vector-effect: non-scaling-stroke (the width is taken in canvas pixels).
    non_scaling: bool,
    fill_opacity: f32,
    stroke_opacity: f32,
    even_odd: bool,
    color: Rgba,
    visible: bool,
    font: f32,
    /// 0 butt, 1 round, 2 square.
    cap: u8,
    /// 0 miter, 1 round, 2 bevel.
    join: u8,
    miter: f32,
}

impl Default for St {
    fn default() -> St {
        St {
            fill: Some(PaintV::Color(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 })),
            stroke: None,
            stroke_width: 1.0,
            non_scaling: false,
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
            even_odd: false,
            color: Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
            visible: true,
            font: 16.0,
            cap: 0,
            join: 0,
            miter: 4.0,
        }
    }
}

fn opacity(v: &str) -> Option<f32> {
    let v = v.trim();
    let n: f32 = match v.strip_suffix('%') {
        Some(p) => p.trim().parse::<f32>().ok()? / 100.0,
        None => v.parse().ok()?,
    };
    Some(n.clamp(0.0, 1.0))
}

/// A `fill` or `stroke` value: a color, or a paint server (gradient, pattern) by id with its fallback color.
#[derive(Clone, Debug)]
enum PaintV {
    Color(Rgba),
    Server(String, Option<Rgba>),
}

/// A gradient's way past its ends (`spreadMethod`).
#[derive(Clone, Copy, PartialEq)]
enum Spread {
    Pad,
    Reflect,
    Repeat,
}

/// A paint ready to color pixels (premultiplied RGBA in 0..1, from device coordinates).
enum Painter {
    Solid([f32; 4]),
    Linear { inv: M, p0: (f32, f32), p1: (f32, f32), stops: Vec<(f32, [f32; 4])>, spread: Spread },
    Radial { inv: M, c: (f32, f32), f: (f32, f32), r: f32, stops: Vec<(f32, [f32; 4])>, spread: Spread },
    /// A pattern tile drawn at `scale` (x, y) device pixels per pattern unit.
    Tile { inv: M, x: f32, y: f32, w: f32, h: f32, scale: (f32, f32), tw: usize, th: usize, px: Vec<[f32; 4]> },
}

fn premul(c: Rgba, a: f32) -> [f32; 4] {
    let a = (c.a as f32 * a).clamp(0.0, 1.0);
    [c.r as f32 / 255.0 * a, c.g as f32 / 255.0 * a, c.b as f32 / 255.0 * a, a]
}

fn spread(t: f32, s: Spread) -> f32 {
    let fl = |v: f32| raster::libm_floor(v) as f32;
    match s {
        Spread::Pad => t.clamp(0.0, 1.0),
        Spread::Repeat => t - fl(t),
        Spread::Reflect => {
            let u = t - 2.0 * fl(t / 2.0);
            if u > 1.0 { 2.0 - u } else { u }
        }
    }
}

fn stop_color(stops: &[(f32, [f32; 4])], t: f32) -> [f32; 4] {
    let Some(first) = stops.first() else { return [0.0; 4] };
    if t <= first.0 {
        return first.1;
    }
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if t <= b {
            let k = if b > a { (t - a) / (b - a) } else { 1.0 };
            return [0, 1, 2, 3].map(|i| ca[i] + (cb[i] - ca[i]) * k);
        }
    }
    stops[stops.len() - 1].1
}

fn invert(m: &M) -> Option<M> {
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-12 {
        return None;
    }
    let (a, b, c, d) = (m[3] / det, -m[1] / det, -m[2] / det, m[0] / det);
    Some([a, b, c, d, -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])])
}

impl Painter {
    fn at(&self, x: f32, y: f32) -> [f32; 4] {
        match self {
            Painter::Solid(c) => *c,
            Painter::Linear { inv, p0, p1, stops, spread: s } => {
                let (u, v) = apply(inv, x, y);
                let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
                let len2 = dx * dx + dy * dy;
                let t = if len2 > 0.0 { ((u - p0.0) * dx + (v - p0.1) * dy) / len2 } else { 1.0 };
                stop_color(stops, spread(t, *s))
            }
            Painter::Radial { inv, c, f, r, stops, spread: s } => {
                let (u, v) = apply(inv, x, y);
                // The circle through the point, of center f + t (c - f) and radius t r.
                let (dx, dy) = (u - f.0, v - f.1);
                let (ex, ey) = (c.0 - f.0, c.1 - f.1);
                let a = ex * ex + ey * ey - r * r;
                let b = dx * ex + dy * ey;
                let dd = dx * dx + dy * dy;
                let t = if a.abs() < 1e-9 {
                    if b.abs() < 1e-9 { 0.0 } else { dd / (2.0 * b) }
                } else {
                    let disc = (b * b - a * dd).max(0.0);
                    let sq = sqrt64(disc as f64) as f32;
                    if a < 0.0 { (b - sq) / a } else { (b + sq) / a }
                };
                stop_color(stops, spread(t, *s))
            }
            Painter::Tile { inv, x: tx, y: ty, w, h, scale, tw, th, px } => {
                let (u, v) = apply(inv, x, y);
                let wrap = |d: f32, len: f32| d - raster::libm_floor(d / len) as f32 * len;
                let (lx, ly) = (wrap(u - tx, *w), wrap(v - ty, *h));
                let (sx, sy) = (((lx * scale.0) as usize).min(tw - 1), ((ly * scale.1) as usize).min(th - 1));
                px[sy * tw + sx]
            }
        }
    }
}

/// A canvas of premultiplied RGBA.
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn paint(&mut self, cov: &[u8], paint: &Painter, alpha: f32) {
        let w = self.w;
        for (i, (p, &k)) in self.px.iter_mut().zip(cov).enumerate() {
            if k == 0 {
                continue;
            }
            let c = paint.at((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            let f = k as f32 / 255.0 * alpha;
            let inv = 1.0 - c[3] * f;
            for j in 0..4 {
                p[j] = c[j] * f + p[j] * inv;
            }
        }
    }
}

/// Viewport size for percentages: width, height and the normalized diagonal (SVG 1.1 §7.10).
#[derive(Clone, Copy)]
struct Vp {
    w: f32,
    h: f32,
}

impl Vp {
    fn diag(&self) -> f32 {
        sqrt64(((self.w * self.w + self.h * self.h) / 2.0) as f64) as f32
    }
}

/// The viewBox mapping into a viewport of `w` × `h` at (x, y) (SVG 1.1 §7.8).
fn view_box_matrix(vb: [f32; 4], par: &str, x: f32, y: f32, w: f32, h: f32) -> M {
    let (sx, sy) = (w / vb[2], h / vb[3]);
    let mut words = par.split_whitespace().filter(|s| *s != "defer");
    let align = words.next().unwrap_or("xMidYMid");
    let slice = words.next() == Some("slice");
    if align == "none" {
        return [sx, 0.0, 0.0, sy, x - vb[0] * sx, y - vb[1] * sy];
    }
    let k = if slice { sx.max(sy) } else { sx.min(sy) };
    let frac = |s: &str| match s {
        "Min" => 0.0,
        "Max" => 1.0,
        _ => 0.5,
    };
    let (ax, ay) = if align.len() == 8 { (frac(&align[1..4]), frac(&align[5..8])) } else { (0.5, 0.5) };
    let tx = x - vb[0] * k + ax * (w - vb[2] * k);
    let ty = y - vb[1] * k + ay * (h - vb[3] * k);
    [k, 0.0, 0.0, k, tx, ty]
}

fn view_box(el: &El) -> Option<[f32; 4]> {
    match numbers(el.attr("viewBox")?).as_slice() {
        [a, b, c, d] if *c > 0.0 && *d > 0.0 => Some([*a, *b, *c, *d]),
        _ => None,
    }
}

/// Flattens a subpath (already in device space after `m`) into a polyline.
fn flatten(sub: &Sub, m: &M) -> Vec<(f32, f32)> {
    let mut pts = vec![apply(m, sub.start.0, sub.start.1)];
    let mut cur = sub.start;
    for s in &sub.segs {
        match *s {
            Seg::Line(x, y) => {
                pts.push(apply(m, x, y));
                cur = (x, y);
            }
            Seg::Quad(cx, cy, x, y) => {
                let (p0, p1, p2) = (apply(m, cur.0, cur.1), apply(m, cx, cy), apply(m, x, y));
                let dd = ((p0.0 - 2.0 * p1.0 + p2.0).abs() + (p0.1 - 2.0 * p1.1 + p2.1).abs()).max(0.0);
                let n = ((sqrt64(dd as f64 * 2.0) as usize) + 1).min(100);
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    pts.push((u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0, u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1));
                }
                cur = (x, y);
            }
            Seg::Cubic(c1x, c1y, c2x, c2y, x, y) => {
                let (p0, p1, p2, p3) = (apply(m, cur.0, cur.1), apply(m, c1x, c1y), apply(m, c2x, c2y), apply(m, x, y));
                let dd = (p0.0 - 2.0 * p1.0 + p2.0).abs().max((p1.0 - 2.0 * p2.0 + p3.0).abs())
                    + (p0.1 - 2.0 * p1.1 + p2.1).abs().max((p1.1 - 2.0 * p2.1 + p3.1).abs());
                let n = ((sqrt64(dd as f64 * 3.0) as usize) + 1).min(100);
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    pts.push((a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0, a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1));
                }
                cur = (x, y);
            }
        }
    }
    pts
}

/// Adds a polygon's edges, turned so that its signed area is positive (strokes are made of many small
/// polygons; with one orientation their overlaps add up instead of cancelling).
fn push_poly(out: &mut Vec<(f32, f32, f32, f32)>, pts: &[(f32, f32)]) {
    if pts.len() < 3 {
        return;
    }
    let mut area = 0.0;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        area += a.0 * b.1 - b.0 * a.1;
    }
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        if area >= 0.0 { out.push((a.0, a.1, b.0, b.1)) } else { out.push((b.0, b.1, a.0, a.1)) }
    }
}

fn circle_poly(c: (f32, f32), r: f32) -> Vec<(f32, f32)> {
    let n = ((r * 2.0) as usize).clamp(8, 64);
    (0..n)
        .map(|i| {
            let (s, co) = sin_cos(i as f32 / n as f32 * 2.0 * core::f32::consts::PI);
            (c.0 + r * co, c.1 + r * s)
        })
        .collect()
}

/// The outline of a stroke of half-width `hw` along a polyline (device space).
fn stroke_edges(pts: &[(f32, f32)], closed: bool, hw: f32, st: &St, out: &mut Vec<(f32, f32, f32, f32)>) {
    let mut p: Vec<(f32, f32)> = Vec::with_capacity(pts.len());
    for &q in pts {
        if p.last().is_none_or(|l: &(f32, f32)| (l.0 - q.0).abs() > 1e-4 || (l.1 - q.1).abs() > 1e-4) {
            p.push(q);
        }
    }
    if closed && p.len() > 1 && p.first() == p.last() {
        p.pop();
    }
    if p.len() == 1 {
        // A zero-length subpath shows only round or square caps.
        match st.cap {
            1 => push_poly(out, &circle_poly(p[0], hw)),
            2 => push_poly(out, &[(p[0].0 - hw, p[0].1 - hw), (p[0].0 + hw, p[0].1 - hw), (p[0].0 + hw, p[0].1 + hw), (p[0].0 - hw, p[0].1 + hw)]),
            _ => {}
        }
        return;
    }
    let n = p.len();
    let count = if closed { n } else { n - 1 };
    let norm = |a: (f32, f32), b: (f32, f32)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = sqrt64((dx * dx + dy * dy) as f64) as f32;
        if l == 0.0 { (0.0, 0.0, 0.0, 0.0) } else { (dx / l, dy / l, -dy / l * hw, dx / l * hw) }
    };
    for i in 0..count {
        let (mut a, mut b) = (p[i], p[(i + 1) % n]);
        let (ux, uy, nx, ny) = norm(a, b);
        if !closed && st.cap == 2 {
            if i == 0 {
                a = (a.0 - ux * hw, a.1 - uy * hw);
            }
            if i + 1 == count {
                b = (b.0 + ux * hw, b.1 + uy * hw);
            }
        }
        push_poly(out, &[(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)]);
    }
    // Joins at the inner vertices (and all of them on a closed path).
    let joins: Vec<usize> = if closed { (0..n).collect() } else { (1..n - 1).collect() };
    for i in joins {
        let (prev, v, next) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
        let (ux1, uy1, nx1, ny1) = norm(prev, v);
        let (ux2, uy2, nx2, ny2) = norm(v, next);
        match st.join {
            1 => push_poly(out, &circle_poly(v, hw)),
            j => {
                // The outer side of the turn.
                let turn = ux1 * uy2 - uy1 * ux2;
                let s = if turn > 0.0 { -1.0 } else { 1.0 };
                let a = (v.0 + s * nx1, v.1 + s * ny1);
                let b = (v.0 + s * nx2, v.1 + s * ny2);
                let cos = (ux1 * ux2 + uy1 * uy2).clamp(-1.0, 1.0);
                // miter length / stroke width = 1 / sin(θ/2), θ the angle between the segments.
                let half_sin = sqrt64(((1.0 - cos) / 2.0) as f64) as f32;
                let half_cos = sqrt64(((1.0 + cos) / 2.0) as f64) as f32;
                if j == 0 && half_cos > 1e-4 && 1.0 / half_cos <= st.miter {
                    // The miter tip: along the bisector of the two outer normals.
                    let (mx, my) = (a.0 + b.0 - 2.0 * v.0, a.1 + b.1 - 2.0 * v.1);
                    let ml = sqrt64((mx * mx + my * my) as f64) as f32;
                    if ml > 1e-6 {
                        let len = hw / half_cos;
                        let tip = (v.0 + mx / ml * len, v.1 + my / ml * len);
                        push_poly(out, &[v, a, tip, b]);
                        continue;
                    }
                }
                let _ = half_sin;
                push_poly(out, &[v, a, b]);
            }
        }
    }
    if !closed && st.cap == 1 {
        push_poly(out, &circle_poly(p[0], hw));
        push_poly(out, &circle_poly(p[n - 1], hw));
    }
}

struct Ctx<'a> {
    root: &'a El,
    canvas: Canvas,
    depth: usize,
}

impl Ctx<'_> {
    fn style_of(&self, el: &El, parent: &St) -> St {
        let mut st = parent.clone();
        if let Some(v) = el.prop("color")
            && let Some(Color::Rgba(c)) = color::parse_str(&v)
        {
            st.color = c;
        }
        if let Some(v) = el.prop("font-size")
            && let Some(f) = length(&v, parent.font, parent.font)
        {
            st.font = f;
        }
        let paint = |v: &str, cur: &Option<PaintV>, st: &St| -> Option<PaintV> {
            let v = v.trim();
            if v.eq_ignore_ascii_case("none") {
                return None;
            }
            if v.eq_ignore_ascii_case("inherit") {
                return cur.clone();
            }
            if v.eq_ignore_ascii_case("currentcolor") {
                return Some(PaintV::Color(st.color));
            }
            if let Some(r) = v.strip_prefix("url(") {
                let (inside, fb) = r.split_once(')').unwrap_or((r, ""));
                let id = inside.trim().trim_matches(['"', '\'']).trim_start_matches('#');
                let fb = fb.trim();
                let fallback = if fb.is_empty() || fb == "none" { None } else { color::parse_str(fb).and_then(|c| rgba(c, st)) };
                return Some(PaintV::Server(String::from(id), fallback));
            }
            match color::parse_str(v) {
                Some(c) => rgba(c, st).map(PaintV::Color),
                None => cur.clone(),
            }
        };
        if let Some(v) = el.prop("fill") {
            st.fill = paint(&v, &parent.fill, &st);
        }
        if let Some(v) = el.prop("stroke") {
            st.stroke = paint(&v, &parent.stroke, &st);
        }
        if let Some(v) = el.prop("stroke-width")
            && let Some(w) = length(&v, 100.0, st.font)
        {
            st.stroke_width = w.max(0.0);
        }
        // Not inherited (SVG 2 §13.9).
        st.non_scaling = el.prop("vector-effect").is_some_and(|v| v == "non-scaling-stroke");
        if let Some(v) = el.prop("fill-opacity").and_then(|v| opacity(&v)) {
            st.fill_opacity = v;
        }
        if let Some(v) = el.prop("stroke-opacity").and_then(|v| opacity(&v)) {
            st.stroke_opacity = v;
        }
        if let Some(v) = el.prop("fill-rule") {
            st.even_odd = v == "evenodd";
        }
        if let Some(v) = el.prop("visibility") {
            st.visible = v == "visible" || (v == "inherit" && parent.visible);
        }
        if let Some(v) = el.prop("stroke-linecap") {
            st.cap = match v.as_str() {
                "round" => 1,
                "square" => 2,
                _ => 0,
            };
        }
        if let Some(v) = el.prop("stroke-linejoin") {
            st.join = match v.as_str() {
                "round" => 1,
                "bevel" => 2,
                _ => 0,
            };
        }
        if let Some(v) = el.prop("stroke-miterlimit").and_then(|v| v.parse::<f32>().ok()) {
            st.miter = v.max(1.0);
        }
        st
    }

    fn draw(&mut self, el: &El, parent: &St, m: M, vp: Vp, alpha: f32) {
        self.depth += 1;
        if self.depth > 64 || el.prop("display").as_deref() == Some("none") {
            self.depth -= 1;
            return;
        }
        let st = self.style_of(el, parent);
        let alpha = alpha * el.prop("opacity").and_then(|v| opacity(&v)).unwrap_or(1.0);
        let parent_m = m;
        let m = mul(parent_m, local_transform(el, vp, st.font, None));
        let lx = |n: &str| el.attr(n).and_then(|v| length(v, vp.w, st.font)).unwrap_or(0.0);
        let ly = |n: &str| el.attr(n).and_then(|v| length(v, vp.h, st.font)).unwrap_or(0.0);
        let shape: Option<Vec<Sub>> = match el.name.as_str() {
            "g" | "a" | "switch" => {
                for k in &el.kids {
                    self.draw(k, &st, m, vp, alpha);
                }
                None
            }
            "svg" => {
                // A nested viewport (the outermost one is set up by `render`).
                let (x, y) = (lx("x"), ly("y"));
                let w = el.attr("width").and_then(|v| length(v, vp.w, st.font)).unwrap_or(vp.w);
                let h = el.attr("height").and_then(|v| length(v, vp.h, st.font)).unwrap_or(vp.h);
                let (m2, vp2) = match view_box(el) {
                    Some(vb) => (mul(m, view_box_matrix(vb, el.attr("preserveAspectRatio").unwrap_or(""), x, y, w, h)), Vp { w: vb[2], h: vb[3] }),
                    None => (mul(m, [1.0, 0.0, 0.0, 1.0, x, y]), Vp { w, h }),
                };
                for k in &el.kids {
                    self.draw(k, &st, m2, vp2, alpha);
                }
                None
            }
            "use" => {
                let href = el.attr("href").or_else(|| el.attr("xlink:href")).unwrap_or("");
                let root = self.root;
                if let Some(id) = href.strip_prefix('#')
                    && let Some(target) = root.find_id(id)
                    && !core::ptr::eq(target, el)
                {
                    let m2 = mul(m, [1.0, 0.0, 0.0, 1.0, lx("x"), ly("y")]);
                    if target.name == "symbol" {
                        let mut g = target.clone();
                        g.name = String::from("svg");
                        g.attrs.retain(|(k, _)| k != "x" && k != "y");
                        if let Some(w) = el.attr("width") {
                            g.attrs.push((String::from("width"), String::from(w)));
                        }
                        if let Some(h) = el.attr("height") {
                            g.attrs.push((String::from("height"), String::from(h)));
                        }
                        self.draw(&g, &st, m2, vp, alpha);
                    } else {
                        self.draw(target, &st, m2, vp, alpha);
                    }
                }
                None
            }
            "rect" => {
                let (x, y) = (lx("x"), ly("y"));
                let w = lx("width");
                let h = ly("height");
                if w <= 0.0 || h <= 0.0 {
                    None
                } else {
                    let rx_a = el.attr("rx").and_then(|v| length(v, vp.w, st.font));
                    let ry_a = el.attr("ry").and_then(|v| length(v, vp.h, st.font));
                    let (rx, ry) = match (rx_a, ry_a) {
                        (Some(a), Some(b)) => (a, b),
                        (Some(a), None) => (a, a),
                        (None, Some(b)) => (b, b),
                        (None, None) => (0.0, 0.0),
                    };
                    let (rx, ry) = (rx.clamp(0.0, w / 2.0), ry.clamp(0.0, h / 2.0));
                    let mut p = PathB::default();
                    if rx > 0.0 && ry > 0.0 {
                        p.move_to(x + rx, y);
                        p.seg(Seg::Line(x + w - rx, y));
                        p.arc(rx, ry, 0.0, false, true, x + w, y + ry);
                        p.seg(Seg::Line(x + w, y + h - ry));
                        p.arc(rx, ry, 0.0, false, true, x + w - rx, y + h);
                        p.seg(Seg::Line(x + rx, y + h));
                        p.arc(rx, ry, 0.0, false, true, x, y + h - ry);
                        p.seg(Seg::Line(x, y + ry));
                        p.arc(rx, ry, 0.0, false, true, x + rx, y);
                    } else {
                        p.move_to(x, y);
                        p.seg(Seg::Line(x + w, y));
                        p.seg(Seg::Line(x + w, y + h));
                        p.seg(Seg::Line(x, y + h));
                    }
                    p.close();
                    Some(p.subs)
                }
            }
            "circle" | "ellipse" => {
                let (cx, cy) = (lx("cx"), ly("cy"));
                let (rx, ry) = if el.name == "circle" {
                    let r = el.attr("r").and_then(|v| length(v, vp.diag(), st.font)).unwrap_or(0.0);
                    (r, r)
                } else {
                    let rx = el.attr("rx").and_then(|v| length(v, vp.w, st.font));
                    let ry = el.attr("ry").and_then(|v| length(v, vp.h, st.font));
                    (rx.or(ry).unwrap_or(0.0), ry.or(rx).unwrap_or(0.0))
                };
                if rx <= 0.0 || ry <= 0.0 {
                    None
                } else {
                    let mut p = PathB::default();
                    p.move_to(cx + rx, cy);
                    p.arc(rx, ry, 0.0, false, true, cx, cy + ry);
                    p.arc(rx, ry, 0.0, false, true, cx - rx, cy);
                    p.arc(rx, ry, 0.0, false, true, cx, cy - ry);
                    p.arc(rx, ry, 0.0, false, true, cx + rx, cy);
                    p.close();
                    Some(p.subs)
                }
            }
            "line" => {
                let mut p = PathB::default();
                p.move_to(lx("x1"), ly("y1"));
                p.seg(Seg::Line(lx("x2"), ly("y2")));
                Some(p.subs)
            }
            "polyline" | "polygon" => {
                let v = numbers(el.attr("points").unwrap_or(""));
                let mut p = PathB::default();
                for (i, c) in v.chunks_exact(2).enumerate() {
                    if i == 0 {
                        p.move_to(c[0], c[1]);
                    } else {
                        p.seg(Seg::Line(c[0], c[1]));
                    }
                }
                if el.name == "polygon" {
                    p.close();
                }
                Some(p.subs)
            }
            "path" => Some(path_data(el.attr("d").unwrap_or(""))),
            _ => None,
        };
        if let Some(subs) = shape
            && st.visible
        {
            // transform-box: fill-box puts the origin and percentages on the shape's own box.
            let m = if fill_box(el) { mul(parent_m, local_transform(el, vp, st.font, Some(bbox_of(&subs)))) } else { m };
            self.paint_shape(&subs, &st, &m, vp, alpha, el.name == "line" || el.name == "polyline");
        }
        self.depth -= 1;
    }

    fn paint_shape(&mut self, subs: &[Sub], st: &St, m: &M, vp: Vp, alpha: f32, open_only: bool) {
        let (w, h) = (self.canvas.w, self.canvas.h);
        let polys: Vec<(Vec<(f32, f32)>, bool)> = subs.iter().map(|s| (flatten(s, m), s.closed)).collect();
        // The bounding box in user space (for objectBoundingBox units).
        let bbox = bbox_of(subs);
        if let Some(fill) = &st.fill
            && !open_only
            && let Some(c) = self.painter(fill, st, m, bbox, vp)
        {
            let mut lines = Vec::new();
            for (pts, _) in &polys {
                for i in 0..pts.len() {
                    let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                    lines.push((a.0, a.1, b.0, b.1));
                }
            }
            if !lines.is_empty() {
                let cov = raster::coverage(&lines, w, h, st.even_odd);
                self.canvas.paint(&cov, &c, alpha * st.fill_opacity);
            }
        }
        if let Some(stroke) = &st.stroke
            && st.stroke_width > 0.0
            && let Some(c) = self.painter(stroke, st, m, bbox, vp)
        {
            // The width scales with the transform (its mean scale; uneven scales are not followed).
            let k = if st.non_scaling { 1.0 } else { sqrt64((m[0] * m[3] - m[1] * m[2]).abs() as f64) as f32 };
            let hw = st.stroke_width * k / 2.0;
            let mut lines = Vec::new();
            for (pts, closed) in &polys {
                stroke_edges(pts, *closed, hw, st, &mut lines);
            }
            if !lines.is_empty() {
                let cov = raster::coverage(&lines, w, h, false);
                self.canvas.paint(&cov, &c, alpha * st.stroke_opacity);
            }
        }
    }

    /// A paint ready for pixels: a color, or a gradient / pattern resolved against the shape (`m` its transform,
    /// `bbox` its user-space bounding box).
    fn painter(&mut self, p: &PaintV, st: &St, m: &M, bbox: [f32; 4], vp: Vp) -> Option<Painter> {
        let (id, fallback) = match p {
            PaintV::Color(c) => return Some(Painter::Solid(premul(*c, 1.0))),
            PaintV::Server(id, fb) => (id, fb),
        };
        let fb = || fallback.map(|c| Painter::Solid(premul(c, 1.0)));
        let root = self.root;
        let Some(el) = root.find_id(id) else { return fb() };
        // The attributes and children a server takes over from the ones it points to (`href`).
        let mut chain = vec![el];
        while chain.len() < 8 {
            let last = chain[chain.len() - 1];
            let Some(h) = last.attr("href").or_else(|| last.attr("xlink:href")).and_then(|h| h.strip_prefix('#')) else { break };
            match root.find_id(h) {
                Some(next) if !chain.iter().any(|c| core::ptr::eq(*c, next)) => chain.push(next),
                _ => break,
            }
        }
        let attr = |n: &str| chain.iter().find_map(|e| e.attr(n));
        let bbox_units = |n: &str| attr(n) != Some("userSpaceOnUse");
        let tf = attr(if el.name == "pattern" { "patternTransform" } else { "gradientTransform" }).map(transform).unwrap_or(ID);
        match el.name.as_str() {
            "linearGradient" | "radialGradient" => {
                let obb = bbox_units("gradientUnits");
                if obb && (bbox[2] <= 0.0 || bbox[3] <= 0.0) {
                    return fb();
                }
                // A coordinate: a fraction of the box (objectBoundingBox) or a user-space length.
                let coord = |n: &str, def: &str, along: f32| -> f32 {
                    let v = attr(n).unwrap_or(def).trim();
                    if obb {
                        match v.strip_suffix('%') {
                            Some(p) => p.trim().parse::<f32>().unwrap_or(0.0) / 100.0,
                            None => v.parse().unwrap_or(0.0),
                        }
                    } else {
                        length(v, along, st.font).unwrap_or(0.0)
                    }
                };
                let space = if obb { mul(*m, mul([bbox[2], 0.0, 0.0, bbox[3], bbox[0], bbox[1]], tf)) } else { mul(*m, tf) };
                let inv = invert(&space)?;
                let stop_el = chain.iter().find(|e| e.kids.iter().any(|k| k.name == "stop")).copied().unwrap_or(el);
                let mut stops: Vec<(f32, [f32; 4])> = Vec::new();
                for k in stop_el.kids.iter().filter(|k| k.name == "stop") {
                    let off = k.attr("offset").map(|v| {
                        let v = v.trim();
                        match v.strip_suffix('%') {
                            Some(p) => p.trim().parse::<f32>().unwrap_or(0.0) / 100.0,
                            None => v.parse().unwrap_or(0.0),
                        }
                    });
                    let off = off.unwrap_or(0.0).clamp(0.0, 1.0).max(stops.last().map_or(0.0, |s| s.0));
                    let c = k.prop("stop-color").and_then(|v| color::parse_str(&v)).and_then(|c| rgba(c, st));
                    let o = k.prop("stop-opacity").and_then(|v| opacity(&v)).unwrap_or(1.0);
                    stops.push((off, premul(c.unwrap_or(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }), o)));
                }
                match stops.len() {
                    0 => return None,
                    1 => return Some(Painter::Solid(stops[0].1)),
                    _ => {}
                }
                let spread = match attr("spreadMethod") {
                    Some("reflect") => Spread::Reflect,
                    Some("repeat") => Spread::Repeat,
                    _ => Spread::Pad,
                };
                if el.name == "linearGradient" {
                    let p0 = (coord("x1", "0%", vp.w), coord("y1", "0%", vp.h));
                    let p1 = (coord("x2", "100%", vp.w), coord("y2", "0%", vp.h));
                    Some(Painter::Linear { inv, p0, p1, stops, spread })
                } else {
                    let c = (coord("cx", "50%", vp.w), coord("cy", "50%", vp.h));
                    let r = coord("r", "50%", vp.diag());
                    if r <= 0.0 {
                        return Some(Painter::Solid(stops[stops.len() - 1].1));
                    }
                    let mut f = (attr("fx").map_or(c.0, |_| coord("fx", "50%", vp.w)), attr("fy").map_or(c.1, |_| coord("fy", "50%", vp.h)));
                    // A focus outside the circle is moved onto it (SVG 1.1 §13.2.3).
                    let (dx, dy) = (f.0 - c.0, f.1 - c.1);
                    let d = sqrt64((dx * dx + dy * dy) as f64) as f32;
                    if d > r * 0.99 {
                        f = (c.0 + dx / d * r * 0.99, c.1 + dy / d * r * 0.99);
                    }
                    Some(Painter::Radial { inv, c, f, r, stops, spread })
                }
            }
            "pattern" => {
                if self.depth > 48 {
                    return fb();
                }
                let obb = bbox_units("patternUnits");
                let content_obb = attr("patternContentUnits") == Some("objectBoundingBox");
                let val = |n: &str, along: f32, size: f32, off: f32| -> f32 {
                    let Some(v) = attr(n) else { return 0.0 };
                    let v = v.trim();
                    if obb {
                        let k = match v.strip_suffix('%') {
                            Some(p) => p.trim().parse::<f32>().unwrap_or(0.0) / 100.0,
                            None => v.parse().unwrap_or(0.0),
                        };
                        off + k * size
                    } else {
                        length(v, along, st.font).unwrap_or(0.0)
                    }
                };
                let (x, y) = (val("x", vp.w, bbox[2], bbox[0]), val("y", vp.h, bbox[3], bbox[1]));
                let (w, h) = (val("width", vp.w, bbox[2], 0.0), val("height", vp.h, bbox[3], 0.0));
                if w <= 0.0 || h <= 0.0 {
                    return None;
                }
                let space = mul(*m, tf);
                let inv = invert(&space)?;
                // The tile is drawn at the device scale of each axis, so that its edges fall where they will show.
                let norm = |a: f32, b: f32| (sqrt64((a * a + b * b) as f64) as f32).max(0.01);
                let scale = (norm(space[0], space[1]), norm(space[2], space[3]));
                let (tw, th) = ((raster::libm_ceil(w * scale.0).max(1) as usize).clamp(1, 2048), (raster::libm_ceil(h * scale.1).max(1) as usize).clamp(1, 2048));
                let scale = (tw as f32 / w, th as f32 / h);
                let content = match chain.iter().find_map(|e| view_box(e)) {
                    Some(vb) => view_box_matrix(vb, attr("preserveAspectRatio").unwrap_or(""), 0.0, 0.0, w, h),
                    None if content_obb => [bbox[2], 0.0, 0.0, bbox[3], 0.0, 0.0],
                    None => ID,
                };
                let cm = mul([scale.0, 0.0, 0.0, scale.1, 0.0, 0.0], content);
                let kids_el = chain.iter().find(|e| !e.kids.is_empty()).copied().unwrap_or(el);
                let mut sub = Ctx { root, canvas: Canvas { w: tw, h: th, px: vec![[0.0; 4]; tw * th] }, depth: self.depth + 8 };
                let pst = sub.style_of(el, &St::default());
                for k in &kids_el.kids {
                    sub.draw(k, &pst, cm, vp, 1.0);
                }
                Some(Painter::Tile { inv, x, y, w, h, scale, tw, th, px: sub.canvas.px })
            }
            _ => fb(),
        }
    }
}

/// The user-space bounding box (x, y, w, h) of some subpaths.
fn bbox_of(subs: &[Sub]) -> [f32; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for s in subs {
        for (x, y) in flatten(s, &ID) {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    if x0 <= x1 { [x0, y0, x1 - x0, y1 - y0] } else { [0.0; 4] }
}

fn fill_box(el: &El) -> bool {
    el.css.as_ref().is_some_and(|s| s.transform_fill_box) || matches!(el.attr("transform-box"), Some("fill-box" | "stroke-box"))
}

/// A `transform-origin` value (one to three parts, the third ignored) in the reference box `rb`.
fn origin(v: &str, rb: [f32; 4], font: f32) -> Option<(f32, f32)> {
    let parts: Vec<&str> = v.split_whitespace().collect();
    let x_of = |p: &str| match p {
        "left" => Some(0.0),
        "center" => Some(rb[2] / 2.0),
        "right" => Some(rb[2]),
        _ => length(p, rb[2], font),
    };
    let y_of = |p: &str| match p {
        "top" => Some(0.0),
        "center" => Some(rb[3] / 2.0),
        "bottom" => Some(rb[3]),
        _ => length(p, rb[3], font),
    };
    let (x, y) = match parts.as_slice() {
        [a] if matches!(*a, "top" | "bottom") => (rb[2] / 2.0, y_of(a)?),
        [a] => (x_of(a)?, rb[3] / 2.0),
        // The vertical part first only between two keywords.
        [a, b, ..] if matches!(*a, "top" | "bottom") || matches!(*b, "left" | "right") => {
            let kw = |p: &str| matches!(p, "left" | "right" | "top" | "bottom" | "center");
            if !kw(a) || !kw(b) {
                return None;
            }
            (x_of(b)?, y_of(a)?)
        }
        [a, b, ..] => (x_of(a)?, y_of(b)?),
        [] => return None,
    };
    Some((rb[0] + x, rb[1] + y))
}

/// An element's own transform (CSS Transforms 1 §6–7 for SVG): the CSS `transform` if the page's style gives one, else
/// the attribute, around `transform-origin`, in the reference box: the view box, or the shape's box (`bbox`) under
/// `transform-box: fill-box`.
fn local_transform(el: &El, vp: Vp, font: f32, bbox: Option<[f32; 4]>) -> M {
    let rb = match bbox {
        Some(b) if fill_box(el) => b,
        _ => [0.0, 0.0, vp.w, vp.h],
    };
    let css = el.css.as_ref().filter(|s| s.has_transform());
    let core = match css {
        Some(s) => {
            let mut m = ID;
            for op in s.translate.iter().chain(s.rotate.iter()).chain(s.scale.iter()).chain(s.transform.iter()) {
                let step = match *op {
                    crate::style::TOp::Translate(x, y) => [1.0, 0.0, 0.0, 1.0, x.resolve(rb[2]), y.resolve(rb[3])],
                    crate::style::TOp::Matrix(k) => k,
                };
                m = mul(m, step);
            }
            m
        }
        None => match el.attr("transform") {
            Some(t) => transform(t),
            None => return ID,
        },
    };
    let o = match el.attr("transform-origin").and_then(|v| origin(v, rb, font)) {
        Some(o) => o,
        None => match &el.css {
            Some(s) => (rb[0] + s.transform_origin.0.resolve(rb[2]), rb[1] + s.transform_origin.1.resolve(rb[3])),
            None => (0.0, 0.0),
        },
    };
    mul(mul([1.0, 0.0, 0.0, 1.0, o.0, o.1], core), [1.0, 0.0, 0.0, 1.0, -o.0, -o.1])
}

fn rgba(c: Color, st: &St) -> Option<Rgba> {
    Some(match c {
        Color::Rgba(c) => c,
        Color::Current => st.color,
    })
}

impl Svg {
    pub fn parse(text: &str) -> Option<Svg> {
        Some(Svg { root: parse_xml(text)? })
    }

    /// An `<svg>` element of an HTML page (its subtree in the SVG namespace).
    pub fn from_dom(doc: &crate::dom::Document, n: crate::dom::NodeId, styles: Option<&crate::style::Styles>) -> Svg {
        fn el(doc: &crate::dom::Document, n: crate::dom::NodeId, styles: Option<&crate::style::Styles>, depth: usize) -> Option<El> {
            let e = doc.element(n)?;
            if e.ns != crate::dom::Ns::Svg || depth > 64 {
                return None;
            }
            let attrs = e
                .attrs
                .iter()
                .map(|a| match a.prefix {
                    Some(p) => (alloc::format!("{p}:{}", a.name), a.value.clone()),
                    None => (a.name.clone(), a.value.clone()),
                })
                .collect();
            let kids = doc.children(n).iter().filter_map(|&k| el(doc, k, styles, depth + 1)).collect();
            let css = styles.and_then(|st| st.get(n)).cloned();
            Some(El { name: e.name.clone(), attrs, kids, css })
        }
        Svg { root: el(doc, n, styles, 0).unwrap_or_else(|| El { name: String::from("svg"), ..El::default() }) }
    }

    pub fn from_bytes(data: &[u8]) -> Option<Svg> {
        let text = match core::str::from_utf8(data) {
            Ok(t) => t,
            Err(e) => core::str::from_utf8(&data[..e.valid_up_to()]).ok()?,
        };
        Svg::parse(text)
    }

    /// The natural width, height and ratio (CSS Images 3 §4.1): a width or height in absolute units gives that
    /// dimension; the ratio comes from the viewBox, or from both dimensions.
    pub fn natural(&self) -> (Option<f32>, Option<f32>, Option<f32>) {
        let abs = |n: &str| {
            let v = self.root.attr(n)?;
            if v.trim().ends_with('%') {
                return None;
            }
            length(v, 0.0, 16.0).filter(|v| *v >= 0.0)
        };
        let (w, h) = (abs("width"), abs("height"));
        let ratio = match (view_box(&self.root), w, h) {
            (_, Some(w), Some(h)) if w > 0.0 && h > 0.0 => Some(w / h),
            (Some(vb), _, _) => Some(vb[2] / vb[3]),
            _ => None,
        };
        (w, h, ratio)
    }

    /// The size to draw the picture at when nothing else sets it (an `<img>`): the natural dimensions, completed
    /// with the ratio, else the default object size 300 × 150 (CSS Images 3 §5.2).
    pub fn default_size(&self) -> (f32, f32) {
        match self.natural() {
            (Some(w), Some(h), _) => (w, h),
            (Some(w), None, Some(r)) => (w, w / r),
            (None, Some(h), Some(r)) => (h * r, h),
            (Some(w), None, None) => (w, 150.0),
            (None, Some(h), None) => (300.0, h),
            (None, None, Some(r)) if r >= 2.0 => (300.0, 300.0 / r),
            (None, None, Some(r)) => (150.0 * r, 150.0),
            (None, None, None) => (300.0, 150.0),
        }
    }

    /// Draws the picture into `w` × `h` pixels (0xTTRRGGBB, TT = 255 - alpha, colors not premultiplied).
    pub fn render(&self, w: usize, h: usize) -> Vec<u32> {
        let (w, h) = (w.clamp(1, 4096), h.clamp(1, 4096));
        // A viewBox of zero width or height turns the drawing off (SVG 1.1 §7.7).
        if let Some(v) = self.root.attr("viewBox")
            && let [_, _, vw, vh] = numbers(v).as_slice()
            && (*vw <= 0.0 || *vh <= 0.0)
        {
            return vec![0xFF00_0000; w * h];
        }
        let mut cx = Ctx { root: &self.root, canvas: Canvas { w, h, px: vec![[0.0; 4]; w * h] }, depth: 0 };
        let (fw, fh) = (w as f32, h as f32);
        let (m, vp) = match view_box(&self.root) {
            Some(vb) => (view_box_matrix(vb, self.root.attr("preserveAspectRatio").unwrap_or(""), 0.0, 0.0, fw, fh), Vp { w: vb[2], h: vb[3] }),
            None => (ID, Vp { w: fw, h: fh }),
        };
        let st = cx.style_of(&self.root, &St::default());
        let alpha = self.root.prop("opacity").and_then(|v| opacity(&v)).unwrap_or(1.0);
        let m = match self.root.attr("transform") {
            Some(t) => mul(m, transform(t)),
            None => m,
        };
        for k in &self.root.kids {
            cx.draw(k, &st, m, vp, alpha);
        }
        cx.canvas
            .px
            .iter()
            .map(|p| {
                if p[3] <= 0.0 {
                    return 0xFF00_0000;
                }
                let a = p[3].min(1.0);
                let ch = |v: f32| ((v / a).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
                let t = 255 - (a * 255.0 + 0.5) as u32;
                t << 24 | ch(p[0]) << 16 | ch(p[1]) << 8 | ch(p[2])
            })
            .collect()
    }
}
