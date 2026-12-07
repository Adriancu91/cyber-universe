//! The properties the engine knows (CSS 2.1 plus what static pages use today), their value grammars, and
//! the shorthands expanded into longhands. A value the grammar does not accept drops the declaration,
//! as CSS Syntax §5 and CSS Cascade §4 say. Custom properties and var() come later in N2; a value using var()
//! is dropped for now.

use super::color::{self, Color};
use super::parser::Cv;
use super::tokenizer::Token;
use super::values::{Len, ident, integer, length, number, url};
use alloc::{string::String, vec, vec::Vec};

macro_rules! props {
    ($($v:ident = $n:literal, $inh:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Prop { $($v),* }
        pub const NAMES: &[&str] = &[$($n),*];
        pub const INHERITED: &[bool] = &[$($inh),*];
        pub const ALL: &[Prop] = &[$(Prop::$v),*];
    };
}

props! {
    Display = "display", false;
    Position = "position", false;
    Float = "float", false;
    Clear = "clear", false;
    Top = "top", false;
    Right = "right", false;
    Bottom = "bottom", false;
    Left = "left", false;
    Width = "width", false;
    Height = "height", false;
    MinWidth = "min-width", false;
    MinHeight = "min-height", false;
    MaxWidth = "max-width", false;
    MaxHeight = "max-height", false;
    MarginTop = "margin-top", false;
    MarginRight = "margin-right", false;
    MarginBottom = "margin-bottom", false;
    MarginLeft = "margin-left", false;
    PaddingTop = "padding-top", false;
    PaddingRight = "padding-right", false;
    PaddingBottom = "padding-bottom", false;
    PaddingLeft = "padding-left", false;
    BorderTopWidth = "border-top-width", false;
    BorderRightWidth = "border-right-width", false;
    BorderBottomWidth = "border-bottom-width", false;
    BorderLeftWidth = "border-left-width", false;
    BorderTopStyle = "border-top-style", false;
    BorderRightStyle = "border-right-style", false;
    BorderBottomStyle = "border-bottom-style", false;
    BorderLeftStyle = "border-left-style", false;
    BorderTopColor = "border-top-color", false;
    BorderRightColor = "border-right-color", false;
    BorderBottomColor = "border-bottom-color", false;
    BorderLeftColor = "border-left-color", false;
    BoxSizing = "box-sizing", false;
    Color = "color", true;
    BackgroundColor = "background-color", false;
    BackgroundImage = "background-image", false;
    BackgroundRepeat = "background-repeat", false;
    BackgroundPositionX = "background-position-x", false;
    BackgroundPositionY = "background-position-y", false;
    FontFamily = "font-family", true;
    FontSize = "font-size", true;
    FontWeight = "font-weight", true;
    FontStyle = "font-style", true;
    FontVariant = "font-variant", true;
    LineHeight = "line-height", true;
    TextAlign = "text-align", true;
    TextDecorationLine = "text-decoration-line", false;
    TextDecorationColor = "text-decoration-color", false;
    TextIndent = "text-indent", true;
    TextTransform = "text-transform", true;
    WhiteSpace = "white-space", true;
    VerticalAlign = "vertical-align", false;
    ListStyleType = "list-style-type", true;
    ListStylePosition = "list-style-position", true;
    ListStyleImage = "list-style-image", true;
    OverflowX = "overflow-x", false;
    OverflowY = "overflow-y", false;
    Visibility = "visibility", true;
    ZIndex = "z-index", false;
    Opacity = "opacity", false;
    BorderCollapse = "border-collapse", true;
    BorderSpacingH = "-cyber-border-spacing-h", true;
    BorderSpacingV = "-cyber-border-spacing-v", true;
    TableLayout = "table-layout", false;
    CaptionSide = "caption-side", true;
    Content = "content", false;
    LetterSpacing = "letter-spacing", true;
    WordSpacing = "word-spacing", true;
    Direction = "direction", true;
    Cursor = "cursor", true;
    OverflowWrap = "overflow-wrap", true;
    WordBreak = "word-break", true;
    TextOverflow = "text-overflow", false;
    Quotes = "quotes", true;
    FlexDirection = "flex-direction", false;
    FlexWrap = "flex-wrap", false;
    FlexGrow = "flex-grow", false;
    FlexShrink = "flex-shrink", false;
    FlexBasis = "flex-basis", false;
    Order = "order", false;
    JustifyContent = "justify-content", false;
    AlignItems = "align-items", false;
    AlignSelf = "align-self", false;
    AlignContent = "align-content", false;
    RowGap = "row-gap", false;
    ColumnGap = "column-gap", false;
}

impl Prop {
    pub fn name(self) -> &'static str {
        NAMES[self as usize]
    }
    pub fn inherited(self) -> bool {
        INHERITED[self as usize]
    }
    pub fn from_name(n: &str) -> Option<Prop> {
        NAMES.iter().position(|x| x.eq_ignore_ascii_case(n)).map(|i| ALL[i])
    }
}

pub const COUNT: usize = NAMES.len();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wide {
    Inherit,
    Initial,
    Unset,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ContentItem {
    Str(String),
    Attr(String),
    OpenQuote,
    CloseQuote,
    NoOpenQuote,
    NoCloseQuote,
    /// counter(name, style)
    Counter(String, String),
}

/// A specified value.
#[derive(Clone, Debug, PartialEq)]
pub enum Sv {
    /// One of the property's keywords (lower-case).
    Kw(&'static str),
    Len(Len),
    Num(f32),
    Int(i32),
    Color(Color),
    Url(String),
    Families(Vec<String>),
    Content(Vec<ContentItem>),
    /// `quotes`: open / close pairs.
    Quotes(Vec<(String, String)>),
    Wide(Wide),
}

/// Text decoration line bits (in `Sv::Int` for text-decoration-line).
pub const UNDERLINE: i32 = 1;
pub const OVERLINE: i32 = 2;
pub const LINE_THROUGH: i32 = 4;

fn kw(c: &Cv, list: &[&'static str]) -> Option<&'static str> {
    let s = c.ident()?;
    list.iter().copied().find(|k| k.eq_ignore_ascii_case(s))
}

const DISPLAY: &[&str] = &[
    "none", "block", "inline", "inline-block", "list-item", "table", "inline-table", "table-row-group", "table-header-group",
    "table-footer-group", "table-row", "table-column-group", "table-column", "table-cell", "table-caption", "flex",
    "inline-flex", "grid", "inline-grid", "contents", "flow-root", "run-in", "ruby", "ruby-text",
];
const BORDER_STYLE: &[&str] = &["none", "hidden", "dotted", "dashed", "solid", "double", "groove", "ridge", "inset", "outset"];
const BORDER_WIDTH: &[&str] = &["thin", "medium", "thick"];
const FONT_SIZE: &[&str] = &["xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large", "larger", "smaller"];
const LIST_STYLE: &[&str] = &[
    "none", "disc", "circle", "square", "decimal", "decimal-leading-zero", "lower-roman", "upper-roman", "lower-alpha",
    "upper-alpha", "lower-latin", "upper-latin", "lower-greek", "disclosure-open", "disclosure-closed",
];
const REPEAT: &[&str] = &["repeat", "repeat-x", "repeat-y", "no-repeat", "space", "round"];
/// Box Alignment 3 keywords for the flex properties ("left" / "right" are accepted for justify-content).
const ALIGN: &[&str] = &[
    "auto", "normal", "stretch", "start", "end", "center", "flex-start", "flex-end", "self-start", "self-end", "baseline",
    "space-between", "space-around", "space-evenly", "left", "right",
];
const OVERFLOW: &[&str] = &["visible", "hidden", "scroll", "auto", "clip", "overlay"];

fn color_of(c: &Cv) -> Option<Sv> {
    color::parse(c).map(Sv::Color)
}

fn len_or(c: &Cv, kws: &[&'static str], pct: bool, nonneg: bool) -> Option<Sv> {
    if let Some(k) = kw(c, kws) {
        return Some(Sv::Kw(k));
    }
    let l = length(c, pct)?;
    if nonneg && l.v < 0.0 {
        return None;
    }
    Some(Sv::Len(l))
}

fn families(v: &[Cv]) -> Option<Sv> {
    let mut out = Vec::new();
    for part in v.split(|c| matches!(c, Cv::Token(Token::Comma))) {
        let items: Vec<&Cv> = part.iter().filter(|c| !c.is_ws()).collect();
        match items.as_slice() {
            [Cv::Token(Token::Str(s))] => out.push(s.clone()),
            [] => return None,
            idents => {
                let mut name = String::new();
                for c in idents {
                    let s = c.ident()?;
                    if !name.is_empty() {
                        name.push(' ');
                    }
                    name.push_str(s);
                }
                out.push(name);
            }
        }
    }
    Some(Sv::Families(out))
}

fn content(v: &[&Cv]) -> Option<Sv> {
    if let [c] = v
        && let Some(k) = kw(c, &["normal", "none"])
    {
        return Some(Sv::Kw(k));
    }
    let mut out = Vec::new();
    for c in v {
        out.push(match c {
            Cv::Token(Token::Str(s)) => ContentItem::Str(s.clone()),
            Cv::Function(f, args) if f.eq_ignore_ascii_case("attr") => {
                let a = args.iter().find(|c| !c.is_ws())?.ident()?;
                ContentItem::Attr(a.to_ascii_lowercase())
            }
            Cv::Function(f, args) if f.eq_ignore_ascii_case("counter") => {
                let parts: Vec<&Cv> = args.iter().filter(|c| !c.is_ws() && !matches!(c, Cv::Token(Token::Comma))).collect();
                let name = parts.first()?.ident()?.into();
                let style = parts.get(1).and_then(|c| c.ident()).unwrap_or("decimal").to_ascii_lowercase();
                ContentItem::Counter(name, style)
            }
            _ => match kw(c, &["open-quote", "close-quote", "no-open-quote", "no-close-quote"])? {
                "open-quote" => ContentItem::OpenQuote,
                "close-quote" => ContentItem::CloseQuote,
                "no-open-quote" => ContentItem::NoOpenQuote,
                _ => ContentItem::NoCloseQuote,
            },
        });
    }
    Some(Sv::Content(out))
}

/// Parses one longhand's value (`v` without whitespace; `raw` with it, for the few that need commas).
pub fn parse_longhand(p: Prop, v: &[&Cv], raw: &[Cv]) -> Option<Sv> {
    use Prop::*;
    if p == FontFamily {
        return families(raw);
    }
    if p == Content {
        return content(v);
    }
    if p == TextDecorationLine {
        let mut bits = 0;
        for c in v {
            let b = match kw(c, &["none", "underline", "overline", "line-through", "blink"])? {
                "none" if v.len() == 1 => return Some(Sv::Int(0)),
                "underline" => UNDERLINE,
                "overline" => OVERLINE,
                "line-through" => LINE_THROUGH,
                "blink" => 0,
                _ => return None,
            };
            if bits & b != 0 {
                return None;
            }
            bits |= b;
        }
        return if v.is_empty() { None } else { Some(Sv::Int(bits)) };
    }
    if p == Quotes {
        if let [c] = v {
            return kw(c, &["none", "auto"]).map(Sv::Kw);
        }
        let mut pairs = Vec::new();
        for ch in v.chunks(2) {
            match ch {
                [Cv::Token(Token::Str(a)), Cv::Token(Token::Str(b))] => pairs.push((a.clone(), b.clone())),
                _ => return None,
            }
        }
        return if pairs.is_empty() { None } else { Some(Sv::Quotes(pairs)) };
    }
    if p == Cursor {
        // A list of urls with fallbacks, then a keyword: keep the keyword.
        return v.last().and_then(|c| c.ident()).map(|_| Sv::Kw("auto"));
    }
    if p == BackgroundRepeat {
        return match v {
            [c] => kw(c, REPEAT).map(Sv::Kw),
            [a, b] => {
                let (a, b) = (kw(a, REPEAT)?, kw(b, REPEAT)?);
                Some(Sv::Kw(match (a, b) {
                    ("repeat", "no-repeat") => "repeat-x",
                    ("no-repeat", "repeat") => "repeat-y",
                    (x, y) if x == y => x,
                    _ => "repeat",
                }))
            }
            _ => None,
        };
    }
    if matches!(p, JustifyContent | AlignItems | AlignSelf | AlignContent) {
        return align(p, v);
    }
    let [c] = v else { return None };
    let c = *c;
    match p {
        Display => kw(c, DISPLAY).map(Sv::Kw),
        Position => kw(c, &["static", "relative", "absolute", "fixed", "sticky"]).map(Sv::Kw),
        Float => kw(c, &["none", "left", "right", "inline-start", "inline-end"]).map(Sv::Kw),
        Clear => kw(c, &["none", "left", "right", "both", "inline-start", "inline-end"]).map(Sv::Kw),
        Top | Right | Bottom | Left => len_or(c, &["auto"], true, false),
        Width | Height => len_or(c, &["auto", "min-content", "max-content", "fit-content"], true, true),
        MinWidth | MinHeight => len_or(c, &["auto", "min-content", "max-content", "fit-content"], true, true),
        MaxWidth | MaxHeight => len_or(c, &["none", "min-content", "max-content", "fit-content"], true, true),
        MarginTop | MarginRight | MarginBottom | MarginLeft => len_or(c, &["auto"], true, false),
        PaddingTop | PaddingRight | PaddingBottom | PaddingLeft => len_or(c, &[], true, true),
        BorderTopWidth | BorderRightWidth | BorderBottomWidth | BorderLeftWidth => len_or(c, BORDER_WIDTH, false, true),
        BorderTopStyle | BorderRightStyle | BorderBottomStyle | BorderLeftStyle => kw(c, BORDER_STYLE).map(Sv::Kw),
        BorderTopColor | BorderRightColor | BorderBottomColor | BorderLeftColor | Prop::Color | BackgroundColor | TextDecorationColor => {
            color_of(c)
        }
        BoxSizing => kw(c, &["content-box", "border-box"]).map(Sv::Kw),
        BackgroundImage | ListStyleImage => {
            if let Some(k) = kw(c, &["none"]) {
                return Some(Sv::Kw(k));
            }
            if let Some(u) = url(c) {
                return Some(Sv::Url(u));
            }
            // Gradients and image-set() are later steps: accepted, drawn as no image.
            match c {
                Cv::Function(f, _) if f.to_ascii_lowercase().contains("gradient") || f.eq_ignore_ascii_case("image-set") => Some(Sv::Kw("none")),
                _ => None,
            }
        }
        BackgroundPositionX => len_or(c, &["left", "center", "right"], true, false),
        BackgroundPositionY => len_or(c, &["top", "center", "bottom"], true, false),
        FontSize => len_or(c, FONT_SIZE, true, true),
        FontWeight => {
            if let Some(k) = kw(c, &["normal", "bold", "bolder", "lighter"]) {
                return Some(Sv::Kw(k));
            }
            let n = number(c)?;
            if (1.0..=1000.0).contains(&n) { Some(Sv::Num(n)) } else { None }
        }
        FontStyle => kw(c, &["normal", "italic", "oblique"]).map(Sv::Kw),
        FontVariant => kw(c, &["normal", "small-caps"]).map(Sv::Kw),
        LineHeight => {
            if let Some(k) = kw(c, &["normal"]) {
                return Some(Sv::Kw(k));
            }
            if let Some(n) = number(c) {
                return if n >= 0.0 { Some(Sv::Num(n)) } else { None };
            }
            len_or(c, &[], true, true)
        }
        TextAlign => kw(c, &["left", "right", "center", "justify", "start", "end", "match-parent", "-webkit-center", "-moz-center", "-webkit-left", "-webkit-right"]).map(|k| {
            Sv::Kw(match k {
                "-webkit-center" | "-moz-center" => "center",
                "-webkit-left" => "left",
                "-webkit-right" => "right",
                "match-parent" => "start",
                k => k,
            })
        }),
        TextIndent => len_or(c, &[], true, false),
        TextTransform => kw(c, &["none", "capitalize", "uppercase", "lowercase"]).map(Sv::Kw),
        WhiteSpace => kw(c, &["normal", "pre", "nowrap", "pre-wrap", "pre-line", "break-spaces"]).map(Sv::Kw),
        VerticalAlign => len_or(c, &["baseline", "sub", "super", "text-top", "text-bottom", "middle", "top", "bottom"], true, false),
        ListStyleType => {
            if let Cv::Token(Token::Str(_)) = c {
                return Some(Sv::Kw("disc"));
            }
            let s = ident(c)?;
            Some(Sv::Kw(LIST_STYLE.iter().copied().find(|k| *k == s).unwrap_or("decimal")))
        }
        ListStylePosition => kw(c, &["inside", "outside"]).map(Sv::Kw),
        OverflowX | OverflowY => kw(c, OVERFLOW).map(|k| Sv::Kw(if k == "overlay" { "auto" } else { k })),
        Visibility => kw(c, &["visible", "hidden", "collapse"]).map(Sv::Kw),
        ZIndex => kw(c, &["auto"]).map(Sv::Kw).or_else(|| integer(c).map(Sv::Int)),
        Opacity => match c {
            Cv::Token(Token::Number(n)) => Some(Sv::Num(n.value as f32)),
            Cv::Token(Token::Percentage(n)) => Some(Sv::Num(n.value as f32 / 100.0)),
            _ => None,
        },
        BorderCollapse => kw(c, &["separate", "collapse"]).map(Sv::Kw),
        BorderSpacingH | BorderSpacingV => len_or(c, &[], false, true),
        TableLayout => kw(c, &["auto", "fixed"]).map(Sv::Kw),
        CaptionSide => kw(c, &["top", "bottom"]).map(Sv::Kw),
        LetterSpacing | WordSpacing => len_or(c, &["normal"], true, false),
        Direction => kw(c, &["ltr", "rtl"]).map(Sv::Kw),
        OverflowWrap => kw(c, &["normal", "break-word", "anywhere"]).map(Sv::Kw),
        WordBreak => kw(c, &["normal", "break-all", "keep-all", "break-word"]).map(Sv::Kw),
        TextOverflow => kw(c, &["clip", "ellipsis"]).map(Sv::Kw),
        FlexDirection => kw(c, &["row", "row-reverse", "column", "column-reverse"]).map(Sv::Kw),
        FlexWrap => kw(c, &["nowrap", "wrap", "wrap-reverse"]).map(Sv::Kw),
        FlexGrow | FlexShrink => number(c).filter(|n| *n >= 0.0).map(Sv::Num),
        FlexBasis => len_or(c, &["auto", "content", "min-content", "max-content", "fit-content"], true, true),
        Order => integer(c).map(Sv::Int),
        RowGap | ColumnGap => len_or(c, &["normal"], true, true),
        _ => None,
    }
}

/// justify-content / align-*: `[safe | unsafe]? <position>`, `[first | last]? baseline`, or a distribution keyword.
/// The keyword list is per property (Box Alignment 3 §5–6); overflow safety is not modelled.
fn align(p: Prop, v: &[&Cv]) -> Option<Sv> {
    let v = match v {
        [s, rest @ ..] if kw(s, &["safe", "unsafe"]).is_some() && rest.len() == 1 => rest,
        _ => v,
    };
    let k = match v {
        [c] => kw(c, ALIGN)?,
        [a, b] if kw(b, &["baseline"]).is_some() => match kw(a, &["first", "last"])? {
            "first" => "baseline",
            _ => "last baseline",
        },
        _ => return None,
    };
    let ok = match p {
        Prop::JustifyContent => !matches!(k, "auto" | "baseline" | "last baseline" | "self-start" | "self-end"),
        Prop::AlignContent => !matches!(k, "auto" | "left" | "right" | "self-start" | "self-end"),
        Prop::AlignItems => !matches!(k, "auto" | "left" | "right" | "space-between" | "space-around" | "space-evenly"),
        _ => !matches!(k, "left" | "right" | "space-between" | "space-around" | "space-evenly"),
    };
    ok.then_some(Sv::Kw(k))
}

/// `flex`: none | [<grow> <shrink>? || <basis>]. A number without a basis makes the basis 0 (Flexbox §7.1).
fn flex(v: &[&Cv]) -> Option<Vec<(Prop, Sv)>> {
    if let [c] = v
        && let Some(k) = kw(c, &["none", "auto"])
    {
        let n = if k == "auto" { 1.0 } else { 0.0 };
        return Some(vec![(FlexGrow, Sv::Num(n)), (FlexShrink, Sv::Num(n)), (FlexBasis, Sv::Kw("auto"))]);
    }
    let (mut grow, mut shrink, mut basis) = (None, None, None);
    let mut i = 0;
    while i < v.len() {
        let c = v[i];
        if grow.is_none()
            && let Some(g) = number(c).filter(|n| *n >= 0.0)
        {
            grow = Some(g);
            if let Some(s) = v.get(i + 1).and_then(|c| number(c)).filter(|n| *n >= 0.0) {
                shrink = Some(s);
                i += 1;
            }
        } else if basis.is_none()
            && let Some(b) = parse_longhand(FlexBasis, &[c], &[])
        {
            basis = Some(b);
        } else {
            return None;
        }
        i += 1;
    }
    if grow.is_none() && basis.is_none() {
        return None;
    }
    Some(vec![
        (FlexGrow, Sv::Num(grow.unwrap_or(1.0))),
        (FlexShrink, Sv::Num(shrink.unwrap_or(1.0))),
        (FlexBasis, basis.unwrap_or(Sv::Len(Len::pct(0.0)))),
    ])
}

fn uses_var(v: &[Cv]) -> bool {
    v.iter().any(|c| match c {
        Cv::Function(n, inner) => n.eq_ignore_ascii_case("var") || n.eq_ignore_ascii_case("env") || uses_var(inner),
        Cv::Block(_, inner) => uses_var(inner),
        _ => false,
    })
}

/// 1–4 values for top / right / bottom / left.
fn four<'a>(v: &[&'a Cv]) -> Option<[&'a Cv; 4]> {
    Some(match *v {
        [a] => [a, a, a, a],
        [a, b] => [a, b, a, b],
        [a, b, c] => [a, b, c, b],
        [a, b, c, d] => [a, b, c, d],
        _ => return None,
    })
}

fn sides(props: [Prop; 4], v: &[&Cv]) -> Option<Vec<(Prop, Sv)>> {
    let vals = four(v)?;
    let mut out = Vec::new();
    for (p, c) in props.iter().zip(vals) {
        out.push((*p, parse_longhand(*p, &[c], &[])?));
    }
    Some(out)
}

use Prop::*;
const MARGIN: [Prop; 4] = [MarginTop, MarginRight, MarginBottom, MarginLeft];
const PADDING: [Prop; 4] = [PaddingTop, PaddingRight, PaddingBottom, PaddingLeft];
const BW: [Prop; 4] = [BorderTopWidth, BorderRightWidth, BorderBottomWidth, BorderLeftWidth];
const BS: [Prop; 4] = [BorderTopStyle, BorderRightStyle, BorderBottomStyle, BorderLeftStyle];
const BC: [Prop; 4] = [BorderTopColor, BorderRightColor, BorderBottomColor, BorderLeftColor];
const INSET: [Prop; 4] = [Top, Right, Bottom, Left];

/// `border` / `border-top` ...: width || style || color, the missing ones reset to their initial values.
fn border_side(v: &[&Cv], w: Prop, s: Prop, c: Prop) -> Option<[(Prop, Sv); 3]> {
    let (mut wv, mut sv, mut cv) = (None, None, None);
    if v.is_empty() || v.len() > 3 {
        return None;
    }
    for x in v {
        if wv.is_none()
            && let Some(val) = parse_longhand(w, &[x], &[])
        {
            wv = Some(val);
        } else if sv.is_none()
            && let Some(val) = parse_longhand(s, &[x], &[])
        {
            sv = Some(val);
        } else if cv.is_none()
            && let Some(val) = parse_longhand(c, &[x], &[])
        {
            cv = Some(val);
        } else {
            return None;
        }
    }
    Some([
        (w, wv.unwrap_or(Sv::Kw("medium"))),
        (s, sv.unwrap_or(Sv::Kw("none"))),
        (c, cv.unwrap_or(Sv::Color(Color::Current))),
    ])
}

fn background(raw: &[Cv]) -> Option<Vec<(Prop, Sv)>> {
    // Several layers: the color comes from the last one, the image from the first (the others are later steps).
    let layers: Vec<&[Cv]> = raw.split(|c| matches!(c, Cv::Token(Token::Comma))).collect();
    let mut out = vec![
        (BackgroundColor, Sv::Color(Color::Rgba(color::Rgba::TRANSPARENT))),
        (BackgroundImage, Sv::Kw("none")),
        (BackgroundRepeat, Sv::Kw("repeat")),
        (BackgroundPositionX, Sv::Len(Len::pct(0.0))),
        (BackgroundPositionY, Sv::Len(Len::pct(0.0))),
    ];
    for (li, layer) in layers.iter().enumerate() {
        let last = li == layers.len() - 1;
        let v: Vec<&Cv> = layer.iter().filter(|c| !c.is_ws()).collect();
        let mut i = 0;
        let mut pos: Vec<&Cv> = Vec::new();
        let mut rep: Vec<&Cv> = Vec::new();
        while i < v.len() {
            let c = v[i];
            if matches!(c, Cv::Token(Token::Delim('/'))) {
                // background-size follows the position: skipped (a later step).
                i += 1;
                while i < v.len() && (length(v[i], true).is_some() || kw(v[i], &["auto", "cover", "contain"]).is_some()) {
                    i += 1;
                }
                continue;
            }
            if last && let Some(col) = color_of(c) {
                out[0].1 = col;
            } else if let Some(img) = parse_longhand(BackgroundImage, &[c], &[]) {
                if li == 0 {
                    out[1].1 = img;
                }
            } else if kw(c, REPEAT).is_some() {
                rep.push(c);
            } else if kw(c, &["scroll", "fixed", "local", "border-box", "padding-box", "content-box", "text"]).is_some() {
            } else if length(c, true).is_some() || kw(c, &["left", "right", "top", "bottom", "center"]).is_some() {
                pos.push(c);
            } else {
                return None;
            }
            i += 1;
        }
        if li == 0 {
            if !rep.is_empty() {
                out[2].1 = parse_longhand(BackgroundRepeat, &rep, &[])?;
            }
            if !pos.is_empty() {
                let (x, y) = position(&pos)?;
                out[3].1 = x;
                out[4].1 = y;
            }
        }
    }
    Some(out)
}

/// background-position with one or two values (the four-value form is a later step).
fn position(v: &[&Cv]) -> Option<(Sv, Sv)> {
    let center = Sv::Len(Len::pct(50.0));
    let k = |c: &Cv| kw(c, &["left", "right", "top", "bottom", "center"]);
    let to_x = |c: &Cv| match k(c) {
        Some("left") => Some(Sv::Len(Len::pct(0.0))),
        Some("right") => Some(Sv::Len(Len::pct(100.0))),
        Some("center") => Some(Sv::Len(Len::pct(50.0))),
        Some(_) => None,
        None => length(c, true).map(Sv::Len),
    };
    let to_y = |c: &Cv| match k(c) {
        Some("top") => Some(Sv::Len(Len::pct(0.0))),
        Some("bottom") => Some(Sv::Len(Len::pct(100.0))),
        Some("center") => Some(Sv::Len(Len::pct(50.0))),
        Some(_) => None,
        None => length(c, true).map(Sv::Len),
    };
    match v {
        [a] => {
            if matches!(k(a), Some("top" | "bottom")) {
                Some((center, to_y(a)?))
            } else {
                Some((to_x(a)?, center))
            }
        }
        [a, b] => {
            if matches!(k(a), Some("top" | "bottom")) || matches!(k(b), Some("left" | "right")) {
                Some((to_x(b)?, to_y(a)?))
            } else {
                Some((to_x(a)?, to_y(b)?))
            }
        }
        _ => None,
    }
}

/// `font`: [style || variant || weight || stretch]? size [/ line-height]? family, or a system font keyword.
fn font(v: &[&Cv], raw: &[Cv]) -> Option<Vec<(Prop, Sv)>> {
    if let [c] = v
        && kw(c, &["caption", "icon", "menu", "message-box", "small-caption", "status-bar"]).is_some()
    {
        return Some(vec![
            (FontStyle, Sv::Kw("normal")),
            (FontVariant, Sv::Kw("normal")),
            (FontWeight, Sv::Kw("normal")),
            (FontSize, Sv::Kw("medium")),
            (LineHeight, Sv::Kw("normal")),
            (FontFamily, Sv::Families(vec!["sans-serif".into()])),
        ]);
    }
    let mut out = vec![(FontStyle, Sv::Kw("normal")), (FontVariant, Sv::Kw("normal")), (FontWeight, Sv::Kw("normal")), (LineHeight, Sv::Kw("normal"))];
    let mut i = 0;
    let mut seen = 0;
    while i < v.len() && seen < 4 {
        let c = v[i];
        if kw(c, &["normal"]).is_some() {
        } else if let Some(s) = kw(c, &["italic", "oblique"]) {
            out[0].1 = Sv::Kw(s);
        } else if let Some(s) = kw(c, &["small-caps"]) {
            out[1].1 = Sv::Kw(s);
        } else if let Some(w) = kw(c, &["bold", "bolder", "lighter"]) {
            out[2].1 = Sv::Kw(w);
        } else if let Some(n) = number(c).filter(|n| (1.0..=1000.0).contains(n)) {
            out[2].1 = Sv::Num(n);
        } else if kw(c, &["ultra-condensed", "extra-condensed", "condensed", "semi-condensed", "semi-expanded", "expanded", "extra-expanded", "ultra-expanded"]).is_some() {
        } else {
            break;
        }
        i += 1;
        seen += 1;
    }
    out.push((FontSize, parse_longhand(FontSize, &[v.get(i)?], &[])?));
    i += 1;
    if matches!(v.get(i), Some(Cv::Token(Token::Delim('/')))) {
        out[3].1 = parse_longhand(LineHeight, &[v.get(i + 1)?], &[])?;
        i += 2;
    }
    // The family is the raw rest: find where it starts in `raw`.
    let target = *v.get(i)?;
    let start = raw.iter().position(|c| core::ptr::eq(c, target))?;
    out.push((FontFamily, families(&raw[start..])?));
    Some(out)
}

/// Parses a declaration into longhands; None when the property is unknown or the value invalid.
pub fn parse_declaration(name: &str, raw: &[Cv]) -> Option<Vec<(Prop, Sv)>> {
    if uses_var(raw) || name.starts_with("--") {
        return None;
    }
    let v: Vec<&Cv> = raw.iter().filter(|c| !c.is_ws()).collect();
    let name = name.to_ascii_lowercase();
    let longhands: Vec<Prop> = match name.as_str() {
        "margin" => MARGIN.to_vec(),
        "padding" => PADDING.to_vec(),
        "border-width" => BW.to_vec(),
        "border-style" => BS.to_vec(),
        "border-color" => BC.to_vec(),
        "inset" => INSET.to_vec(),
        "border" => [BW, BS, BC].concat(),
        "border-top" => vec![BorderTopWidth, BorderTopStyle, BorderTopColor],
        "border-right" => vec![BorderRightWidth, BorderRightStyle, BorderRightColor],
        "border-bottom" => vec![BorderBottomWidth, BorderBottomStyle, BorderBottomColor],
        "border-left" => vec![BorderLeftWidth, BorderLeftStyle, BorderLeftColor],
        "background" => vec![BackgroundColor, BackgroundImage, BackgroundRepeat, BackgroundPositionX, BackgroundPositionY],
        "background-position" => vec![BackgroundPositionX, BackgroundPositionY],
        "font" => vec![FontStyle, FontVariant, FontWeight, FontSize, LineHeight, FontFamily],
        "list-style" => vec![ListStyleType, ListStylePosition, ListStyleImage],
        "overflow" => vec![OverflowX, OverflowY],
        "text-decoration" => vec![TextDecorationLine, TextDecorationColor],
        "border-spacing" => vec![BorderSpacingH, BorderSpacingV],
        "word-wrap" => vec![OverflowWrap],
        "margin-block" => vec![MarginTop, MarginBottom],
        "margin-inline" => vec![MarginLeft, MarginRight],
        "padding-block" => vec![PaddingTop, PaddingBottom],
        "padding-inline" => vec![PaddingLeft, PaddingRight],
        "margin-block-start" => vec![MarginTop],
        "margin-block-end" => vec![MarginBottom],
        "margin-inline-start" => vec![MarginLeft],
        "margin-inline-end" => vec![MarginRight],
        "padding-block-start" => vec![PaddingTop],
        "padding-block-end" => vec![PaddingBottom],
        "padding-inline-start" => vec![PaddingLeft],
        "padding-inline-end" => vec![PaddingRight],
        "inset-block-start" => vec![Top],
        "inset-block-end" => vec![Bottom],
        "inset-inline-start" => vec![Left],
        "inset-inline-end" => vec![Right],
        "inline-size" => vec![Width],
        "block-size" => vec![Height],
        "min-inline-size" => vec![MinWidth],
        "min-block-size" => vec![MinHeight],
        "max-inline-size" => vec![MaxWidth],
        "max-block-size" => vec![MaxHeight],
        "flex" => vec![FlexGrow, FlexShrink, FlexBasis],
        "flex-flow" => vec![FlexDirection, FlexWrap],
        "gap" | "grid-gap" => vec![RowGap, ColumnGap],
        "grid-row-gap" => vec![RowGap],
        "grid-column-gap" => vec![ColumnGap],
        "place-content" => vec![AlignContent, JustifyContent],
        "place-items" => vec![AlignItems],
        "place-self" => vec![AlignSelf],
        _ => vec![Prop::from_name(&name).filter(|p| !p.name().starts_with("-cyber"))?],
    };
    // inherit / initial / unset / revert apply to every longhand.
    if let [c] = v.as_slice()
        && let Some(w) = kw(c, &["inherit", "initial", "unset", "revert", "revert-layer"])
    {
        let w = match w {
            "inherit" => Wide::Inherit,
            "initial" => Wide::Initial,
            _ => Wide::Unset,
        };
        return Some(longhands.into_iter().map(|p| (p, Sv::Wide(w))).collect());
    }
    match name.as_str() {
        "margin" => sides(MARGIN, &v),
        "padding" => sides(PADDING, &v),
        "border-width" => sides(BW, &v),
        "border-style" => sides(BS, &v),
        "border-color" => sides(BC, &v),
        "inset" => sides(INSET, &v),
        "border" => {
            let [w, s, c] = border_side(&v, BorderTopWidth, BorderTopStyle, BorderTopColor)?;
            let mut out = Vec::new();
            for k in 0..4 {
                out.push((BW[k], w.1.clone()));
                out.push((BS[k], s.1.clone()));
                out.push((BC[k], c.1.clone()));
            }
            Some(out)
        }
        "border-top" | "border-right" | "border-bottom" | "border-left" => {
            Some(border_side(&v, longhands[0], longhands[1], longhands[2])?.to_vec())
        }
        "background" => background(raw),
        "background-position" => {
            let first: Vec<&Cv> = raw.split(|c| matches!(c, Cv::Token(Token::Comma))).next()?.iter().filter(|c| !c.is_ws()).collect();
            let (x, y) = position(&first)?;
            Some(vec![(BackgroundPositionX, x), (BackgroundPositionY, y)])
        }
        "font" => font(&v, raw),
        "list-style" => {
            let (mut t, mut p, mut img) = (None, None, None);
            let mut nones = 0;
            for c in &v {
                if kw(c, &["none"]).is_some() {
                    nones += 1;
                } else if p.is_none()
                    && let Some(x) = parse_longhand(ListStylePosition, &[c], &[])
                {
                    p = Some(x);
                } else if img.is_none()
                    && let Some(x @ Sv::Url(_)) = parse_longhand(ListStyleImage, &[c], &[])
                {
                    img = Some(x);
                } else if t.is_none()
                    && let Some(x) = parse_longhand(ListStyleType, &[c], &[])
                {
                    t = Some(x);
                } else {
                    return None;
                }
            }
            if nones > 0 && t.is_none() {
                t = Some(Sv::Kw("none"));
            }
            Some(vec![
                (ListStyleType, t.unwrap_or(Sv::Kw("disc"))),
                (ListStylePosition, p.unwrap_or(Sv::Kw("outside"))),
                (ListStyleImage, img.unwrap_or(Sv::Kw("none"))),
            ])
        }
        "overflow" => {
            let (a, b) = match v.as_slice() {
                [a] => (*a, *a),
                [a, b] => (*a, *b),
                _ => return None,
            };
            Some(vec![(OverflowX, parse_longhand(OverflowX, &[a], &[])?), (OverflowY, parse_longhand(OverflowY, &[b], &[])?)])
        }
        "text-decoration" => {
            let mut lines = Vec::new();
            let mut col = None;
            for c in &v {
                if let Some(x) = color_of(c) {
                    col = Some(x);
                } else if kw(c, &["solid", "double", "dotted", "dashed", "wavy"]).is_some() {
                } else if kw(c, &["auto", "from-font"]).is_some() || length(c, true).is_some() {
                } else {
                    lines.push(*c);
                }
            }
            let line = if lines.is_empty() { Sv::Int(0) } else { parse_longhand(TextDecorationLine, &lines, &[])? };
            Some(vec![(TextDecorationLine, line), (TextDecorationColor, col.unwrap_or(Sv::Color(Color::Current)))])
        }
        "margin-block" | "margin-inline" | "padding-block" | "padding-inline" => {
            let (a, b) = match v.as_slice() {
                [a] => (*a, *a),
                [a, b] => (*a, *b),
                _ => return None,
            };
            let (p, q) = (longhands[0], longhands[1]);
            Some(vec![(p, parse_longhand(p, &[a], &[])?), (q, parse_longhand(q, &[b], &[])?)])
        }
        "flex" => flex(&v),
        "flex-flow" => {
            let (mut d, mut w) = (None, None);
            if v.is_empty() || v.len() > 2 {
                return None;
            }
            for c in &v {
                if d.is_none()
                    && let Some(x) = parse_longhand(FlexDirection, &[c], &[])
                {
                    d = Some(x);
                } else if w.is_none()
                    && let Some(x) = parse_longhand(FlexWrap, &[c], &[])
                {
                    w = Some(x);
                } else {
                    return None;
                }
            }
            Some(vec![(FlexDirection, d.unwrap_or(Sv::Kw("row"))), (FlexWrap, w.unwrap_or(Sv::Kw("nowrap")))])
        }
        "gap" | "grid-gap" => {
            let (a, b) = match v.as_slice() {
                [a] => (*a, *a),
                [a, b] => (*a, *b),
                _ => return None,
            };
            Some(vec![(RowGap, parse_longhand(RowGap, &[a], &[])?), (ColumnGap, parse_longhand(ColumnGap, &[b], &[])?)])
        }
        "grid-row-gap" | "grid-column-gap" => {
            let p = longhands[0];
            Some(vec![(p, parse_longhand(p, &v, raw)?)])
        }
        "place-content" | "place-items" | "place-self" => {
            // The first value is the align-* one; the justify-* half only matters for grid (a later step).
            let first = match v.as_slice() {
                [a, ..] if kw(a, &["first", "last", "safe", "unsafe"]).is_some() => &v[..2.min(v.len())],
                [_, ..] => &v[..1],
                [] => return None,
            };
            let p = longhands[0];
            let mut out = vec![(p, parse_longhand(p, first, raw)?)];
            if name == "place-content" {
                let rest = if v.len() > first.len() { &v[first.len()..] } else { first };
                out.push((JustifyContent, parse_longhand(JustifyContent, rest, raw).unwrap_or(Sv::Kw("normal"))));
            }
            Some(out)
        }
        "border-spacing" => {
            let (a, b) = match v.as_slice() {
                [a] => (*a, *a),
                [a, b] => (*a, *b),
                _ => return None,
            };
            Some(vec![(BorderSpacingH, parse_longhand(BorderSpacingH, &[a], &[])?), (BorderSpacingV, parse_longhand(BorderSpacingV, &[b], &[])?)])
        }
        _ => {
            let p = longhands[0];
            Some(vec![(p, parse_longhand(p, &v, raw)?)])
        }
    }
}
