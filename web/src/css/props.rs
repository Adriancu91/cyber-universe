//! The properties the engine knows (CSS 2.1 plus what static pages use today), their value grammars, and
//! the shorthands expanded into longhands. A value the grammar does not accept drops the declaration,
//! as CSS Syntax §5 and CSS Cascade §4 say. Custom properties (`--name`) keep their tokens; a value using
//! var() is kept raw for every longhand it sets and parsed at computed-value time, after the substitution
//! (CSS Variables 1 §3).

use super::color::{self, Color};
use super::parser::Cv;
use super::tokenizer::Token;
use super::values::{Len, ident, integer, length, number, url};
use alloc::{rc::Rc, string::String, vec, vec::Vec};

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
    UnicodeBidi = "unicode-bidi", false;
    Color = "color", true;
    BackgroundColor = "background-color", false;
    BackgroundImage = "background-image", false;
    BackgroundRepeat = "background-repeat", false;
    BackgroundAttachment = "background-attachment", false;
    BackgroundPositionX = "background-position-x", false;
    BackgroundPositionY = "background-position-y", false;
    FontFamily = "font-family", true;
    FontSize = "font-size", true;
    FontWeight = "font-weight", true;
    FontStyle = "font-style", true;
    FontVariant = "font-variant", true;
    LineHeight = "line-height", true;
    TextAlign = "text-align", true;
    TextAlignLast = "text-align-last", true;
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
    OverflowClipMargin = "overflow-clip-margin", false;
    Clip = "clip", false;
    Fill = "fill", true;
    Stroke = "stroke", true;
    StrokeWidth = "stroke-width", true;
    FillOpacity = "fill-opacity", true;
    StrokeOpacity = "stroke-opacity", true;
    FillRule = "fill-rule", true;
    StrokeLinecap = "stroke-linecap", true;
    StrokeLinejoin = "stroke-linejoin", true;
    StrokeMiterlimit = "stroke-miterlimit", true;
    VectorEffect = "vector-effect", false;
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
    LineBreak = "line-break", true;
    TextJustify = "text-justify", true;
    TabSize = "tab-size", true;
    MarginTrim = "margin-trim", false;
    TextWrapMode = "text-wrap-mode", true;
    TextWrapStyle = "text-wrap-style", true;
    WhiteSpaceTrim = "white-space-trim", false;
    WhiteSpaceCollapse = "white-space-collapse", true;
    Contain = "contain", false;
    GridLanesPack = "grid-lanes-pack", false;
    FlexLineCount = "flex-line-count", false;
    ContainIntrinsicWidth = "contain-intrinsic-width", false;
    ContainIntrinsicHeight = "contain-intrinsic-height", false;
    ContainerType = "container-type", false;
    TextOverflow = "text-overflow", false;
    Quotes = "quotes", true;
    CounterReset = "counter-reset", false;
    CounterSet = "counter-set", false;
    CounterIncrement = "counter-increment", false;
    FlexDirection = "flex-direction", false;
    FlexWrap = "flex-wrap", false;
    FlexGrow = "flex-grow", false;
    FlexShrink = "flex-shrink", false;
    FlexBasis = "flex-basis", false;
    Order = "order", false;
    LineClamp = "line-clamp", false;
    WebkitLineClamp = "-webkit-line-clamp", false;
    WebkitBoxOrient = "-webkit-box-orient", false;
    JustifyContent = "justify-content", false;
    AlignItems = "align-items", false;
    AlignSelf = "align-self", false;
    AlignContent = "align-content", false;
    RowGap = "row-gap", false;
    ColumnGap = "column-gap", false;
    JustifyItems = "justify-items", false;
    JustifySelf = "justify-self", false;
    GridTemplateColumns = "grid-template-columns", false;
    GridTemplateRows = "grid-template-rows", false;
    GridTemplateAreas = "grid-template-areas", false;
    GridAutoColumns = "grid-auto-columns", false;
    GridAutoRows = "grid-auto-rows", false;
    GridAutoFlow = "grid-auto-flow", false;
    GridRowStart = "grid-row-start", false;
    GridRowEnd = "grid-row-end", false;
    GridColumnStart = "grid-column-start", false;
    GridColumnEnd = "grid-column-end", false;
    GridLanesDirection = "grid-lanes-direction", false;
    FitTolerance = "fit-tolerance", false;
    Transform = "transform", false;
    TransformOrigin = "transform-origin", false;
    TransformBox = "transform-box", false;
    Translate = "translate", false;
    Rotate = "rotate", false;
    Scale = "scale", false;
    AspectRatio = "aspect-ratio", false;
    BackgroundSize = "background-size", false;
    BorderTopLeftRadius = "border-top-left-radius", false;
    BorderTopRightRadius = "border-top-right-radius", false;
    BorderBottomRightRadius = "border-bottom-right-radius", false;
    BorderBottomLeftRadius = "border-bottom-left-radius", false;
    // The custom properties (`--name`): every declaration of one carries this property (internal name).
    CustomProps = "-cyber-custom", true;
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
    /// counters(name, separator, style)
    Counters(String, String, String),
    /// An image: url(...).
    Url(String),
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
    /// counter-reset / -set / -increment: (name, value) pairs; empty for `none`.
    Counters(Vec<(String, i32)>),
    /// grid-template-*: the track list (empty for `none`); grid-auto-*: the sizes.
    Tracks(Vec<TrackItem>),
    /// grid-template-areas: the rows of cell names ("." = no area).
    Areas(Vec<Vec<String>>),
    Line(GridLine),
    /// transform and the individual transform properties: the functions in order (empty for `none`).
    Transform(Vec<TFn>),
    /// transform-origin: x and y.
    Pos(Len, Len),
    /// background-size: width and height (None = auto).
    Size(Option<Len>, Option<Len>),
    /// clip: rect(top, right, bottom, left) (None = auto).
    ClipRect([Option<Len>; 4]),
    /// overflow-clip-margin: the box the clip starts from and how far beyond it.
    ClipMargin(&'static str, Len),
    /// The background list properties with several layers (comma-separated): one value per layer, the top one first.
    Layers(Vec<Sv>),
    /// background-image: a gradient.
    Gradient(Rc<super::gradient::Specified>),
    /// aspect-ratio: width / height, and whether `auto` came with it (a replaced element's own ratio wins).
    Ratio(f32, bool),
    /// The SVG painting properties (fill, stroke and the rest): the value as SVG reads it.
    Text(String),
    /// width / min-width / max-width / flex-basis: `fit-content(<length-percentage>)`.
    FitLen(Len),
    /// flex-basis: `stretch(<length-percentage>)` (the margin box fills that length).
    StretchLen(Len),
    /// A custom property's declared value: its name (case-sensitive) and tokens.
    Custom(Rc<str>, Rc<[Cv]>),
    /// A value with var() inside: the declared property's name (a longhand or a shorthand) and its raw tokens.
    Pending(Rc<str>, Rc<[Cv]>),
    Wide(Wide),
}

/// One transform function (CSS Transforms 1 §12, 2D; the 3D forms keep their 2D part).
#[derive(Clone, Debug, PartialEq)]
pub enum TFn {
    Translate(Len, Len),
    Scale(f32, f32),
    /// Radians, clockwise.
    Rotate(f32),
    Skew(f32, f32),
    /// matrix(a, b, c, d, e, f)
    Matrix([f32; 6]),
}

/// An `<angle>` in radians (a unitless 0 is allowed).
fn angle(c: &Cv) -> Option<f32> {
    const PI: f32 = core::f32::consts::PI;
    match c {
        Cv::Token(Token::Dimension(n, u)) => {
            let v = n.value as f32;
            Some(match u.to_ascii_lowercase().as_str() {
                "deg" => v * PI / 180.0,
                "rad" => v,
                "grad" => v * PI / 200.0,
                "turn" => v * 2.0 * PI,
                _ => return None,
            })
        }
        Cv::Token(Token::Number(n)) if n.value == 0.0 => Some(0.0),
        _ => None,
    }
}

/// A number or a percentage (scale()), as a factor.
fn factor(c: &Cv) -> Option<f32> {
    match c {
        Cv::Token(Token::Percentage(n)) => Some(n.value as f32 / 100.0),
        _ => number(c),
    }
}

/// The `transform` value: `none` or a list of transform functions.
fn transform_list(v: &[&Cv]) -> Option<Vec<TFn>> {
    if let [c] = v
        && kw(c, &["none"]).is_some()
    {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for c in v {
        let Cv::Function(name, inner) = c else { return None };
        let args: Vec<Vec<&Cv>> =
            inner.split(|c| matches!(c, Cv::Token(Token::Comma))).map(|p| p.iter().filter(|c| !c.is_ws()).collect()).collect();
        let one = |i: usize| -> Option<&Cv> {
            match args.get(i).map(|a| a.as_slice()) {
                Some([c]) => Some(*c),
                _ => None,
            }
        };
        let n = if args.len() == 1 && args[0].is_empty() { 0 } else { args.len() };
        let len = |i: usize| length(one(i)?, true);
        let f = match name.to_ascii_lowercase().as_str() {
            "translate" if n == 1 => TFn::Translate(len(0)?, Len::ZERO),
            "translate" if n == 2 => TFn::Translate(len(0)?, len(1)?),
            "translatex" if n == 1 => TFn::Translate(len(0)?, Len::ZERO),
            "translatey" if n == 1 => TFn::Translate(Len::ZERO, len(0)?),
            "translatez" if n == 1 => {
                length(one(0)?, false)?;
                continue;
            }
            "translate3d" if n == 3 => {
                length(one(2)?, false)?;
                TFn::Translate(len(0)?, len(1)?)
            }
            "scale" if n == 1 => {
                let k = factor(one(0)?)?;
                TFn::Scale(k, k)
            }
            "scale" if n == 2 => TFn::Scale(factor(one(0)?)?, factor(one(1)?)?),
            "scalex" if n == 1 => TFn::Scale(factor(one(0)?)?, 1.0),
            "scaley" if n == 1 => TFn::Scale(1.0, factor(one(0)?)?),
            "scalez" if n == 1 => {
                factor(one(0)?)?;
                continue;
            }
            "scale3d" if n == 3 => TFn::Scale(factor(one(0)?)?, factor(one(1)?)?),
            "rotate" | "rotatez" if n == 1 => TFn::Rotate(angle(one(0)?)?),
            "skew" if n == 1 => TFn::Skew(angle(one(0)?)?, 0.0),
            "skew" if n == 2 => TFn::Skew(angle(one(0)?)?, angle(one(1)?)?),
            "skewx" if n == 1 => TFn::Skew(angle(one(0)?)?, 0.0),
            "skewy" if n == 1 => TFn::Skew(0.0, angle(one(0)?)?),
            "matrix" if n == 6 => {
                let mut m = [0.0; 6];
                for (i, x) in m.iter_mut().enumerate() {
                    *x = number(one(i)?)?;
                }
                TFn::Matrix(m)
            }
            _ => return None,
        };
        out.push(f);
    }
    Some(out)
}

/// transform-origin: one to three values (the z offset is read and left out).
fn origin(v: &[&Cv]) -> Option<Sv> {
    let (x_kw, y_kw) = (["left", "center", "right"], ["top", "center", "bottom"]);
    let pos = |c: &Cv, kws: &[&str; 3]| -> Option<Len> {
        if let Some(k) = ident(c) {
            let i = kws.iter().position(|x| *x == k)?;
            return Some(Len::pct(i as f32 * 50.0));
        }
        length(c, true)
    };
    let v = match v {
        [a, b, z] => {
            length(z, false)?;
            [*a, *b]
        }
        [a, b] => [*a, *b],
        [a] => {
            // One value: a keyword names its axis; a length is x.
            if let Some(k) = ident(a)
                && (k == "top" || k == "bottom")
            {
                return Some(Sv::Pos(Len::pct(50.0), pos(a, &y_kw)?));
            }
            return Some(Sv::Pos(pos(a, &x_kw)?, Len::pct(50.0)));
        }
        _ => return None,
    };
    // Two values: x then y, unless the keywords say otherwise (`top left`).
    let swapped = ident(v[0]).is_some_and(|k| k == "top" || k == "bottom") || ident(v[1]).is_some_and(|k| k == "left" || k == "right");
    let (a, b) = if swapped { (v[1], v[0]) } else { (v[0], v[1]) };
    Some(Sv::Pos(pos(a, &x_kw)?, pos(b, &y_kw)?))
}

/// A grid track's breadth (CSS Grid 1 §7.2).
#[derive(Clone, Debug, PartialEq)]
pub enum Breadth {
    Len(Len),
    Fr(f32),
    Auto,
    MinContent,
    MaxContent,
}

/// One track size: a breadth, `minmax(min, max)` or `fit-content(limit)`.
#[derive(Clone, Debug, PartialEq)]
pub enum TrackSize {
    One(Breadth),
    MinMax(Breadth, Breadth),
    FitContent(Len),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepeatCount {
    Count(u32),
    AutoFill,
    AutoFit,
}

/// One item of a track list: line names, a track, or `repeat()`.
#[derive(Clone, Debug, PartialEq)]
pub enum TrackItem {
    Names(Vec<String>),
    Size(TrackSize),
    Repeat(RepeatCount, Vec<TrackItem>),
    /// `subgrid` (CSS Grid 2 §9): the tracks come from the parent grid; only line names follow it.
    Subgrid,
}

/// A grid line reference (CSS Grid 1 §8.3): auto, `[span] <integer> [name]`, or a name.
#[derive(Clone, Debug, PartialEq)]
pub enum GridLine {
    Auto,
    Line(i32, Option<String>),
    Span(u32, Option<String>),
    Name(String),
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
    "inline-flex", "grid", "inline-grid", "grid-lanes", "inline-grid-lanes", "contents", "flow-root", "run-in", "ruby", "ruby-text",
    "-webkit-box", "-webkit-inline-box",
];
const BORDER_STYLE: &[&str] = &["none", "hidden", "dotted", "dashed", "solid", "double", "groove", "ridge", "inset", "outset"];
const BORDER_WIDTH: &[&str] = &["thin", "medium", "thick"];
const FONT_SIZE: &[&str] = &["xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large", "larger", "smaller"];
const LIST_STYLE: &[&str] = &[
    "none", "disc", "circle", "square", "decimal", "decimal-leading-zero", "lower-roman", "upper-roman", "lower-alpha",
    "upper-alpha", "lower-latin", "upper-latin", "lower-greek", "disclosure-open", "disclosure-closed", "armenian",
    "upper-armenian", "lower-armenian", "georgian",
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
            c if url(c).is_some() => ContentItem::Url(url(c)?),
            Cv::Function(f, args) if f.eq_ignore_ascii_case("attr") => {
                let a = args.iter().find(|c| !c.is_ws())?.ident()?;
                ContentItem::Attr(String::from(a))
            }
            Cv::Function(f, args) if f.eq_ignore_ascii_case("counter") => {
                let parts: Vec<&Cv> = args.iter().filter(|c| !c.is_ws() && !matches!(c, Cv::Token(Token::Comma))).collect();
                // counter(name) or counter(name, style): anything more makes the declaration invalid.
                if parts.len() > 2 || (parts.len() == 2 && parts[1].ident().is_none()) {
                    return None;
                }
                let name = parts.first()?.ident()?.into();
                let style = parts.get(1).and_then(|c| c.ident()).unwrap_or("decimal").to_ascii_lowercase();
                ContentItem::Counter(name, style)
            }
            Cv::Function(f, args) if f.eq_ignore_ascii_case("counters") => {
                let parts: Vec<&Cv> = args.iter().filter(|c| !c.is_ws() && !matches!(c, Cv::Token(Token::Comma))).collect();
                let name = parts.first()?.ident()?.into();
                let Cv::Token(Token::Str(sep)) = parts.get(1)? else { return None };
                if parts.len() > 3 || (parts.len() == 3 && parts[2].ident().is_none()) {
                    return None;
                }
                let style = parts.get(2).and_then(|c| c.ident()).unwrap_or("decimal").to_ascii_lowercase();
                ContentItem::Counters(name, sep.clone(), style)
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
    if matches!(p, BackgroundImage | BackgroundRepeat | BackgroundAttachment | BackgroundSize | BackgroundPositionX | BackgroundPositionY)
        && v.iter().any(|c| is_comma(c))
    {
        let layers = v.split(|c| is_comma(c)).map(|l| parse_longhand(p, l, &[])).collect::<Option<Vec<_>>>()?;
        return Some(Sv::Layers(layers));
    }
    // line-clamp: <integer> auto (the lines, and no more than fit in the height): kept as the negative number.
    if p == LineClamp && v.len() == 2 {
        let n = integer(v[0]).filter(|n| *n > 0)?;
        return (kw(v[1], &["auto"])? == "auto").then_some(Sv::Int(-n));
    }
    // contain-intrinsic-width / -height: none | <length> | auto <length> (the remembered size is never kept here).
    if matches!(p, ContainIntrinsicWidth | ContainIntrinsicHeight) {
        return match v {
            [a] => len_or(a, &["none"], false, true),
            [a, b] if kw(a, &["auto"]).is_some() => len_or(b, &[], false, true),
            _ => None,
        };
    }
    // flex-wrap: nowrap | [wrap | wrap-reverse] || balance.
    if p == FlexWrap && v.len() == 2 {
        let a = kw(v[0], &["wrap", "wrap-reverse", "balance"])?;
        let b = kw(v[1], &["wrap", "wrap-reverse", "balance"])?;
        return match (a, b) {
            ("wrap", "balance") | ("balance", "wrap") => Some(Sv::Kw("balance")),
            ("wrap-reverse", "balance") | ("balance", "wrap-reverse") => Some(Sv::Kw("wrap-reverse balance")),
            _ => None,
        };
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
    // margin-trim: none | block || inline | block-start || inline-start || block-end || inline-end, as bits
    // (1 block-start, 2 block-end, 4 inline-start, 8 inline-end).
    if p == MarginTrim {
        let mut bits = 0;
        let mut sides = false;
        for c in v {
            let (b, side) = match kw(c, &["none", "block", "inline", "block-start", "block-end", "inline-start", "inline-end"])? {
                "none" if v.len() == 1 => return Some(Sv::Int(0)),
                "block" => (3, false),
                "inline" => (12, false),
                "block-start" => (1, true),
                "block-end" => (2, true),
                "inline-start" => (4, true),
                "inline-end" => (8, true),
                _ => return None,
            };
            if bits & b != 0 || (bits != 0 && side != sides) {
                return None;
            }
            sides = side;
            bits |= b;
        }
        return if v.is_empty() { None } else { Some(Sv::Int(bits)) };
    }
    // contain: none | strict | content | [size | inline-size] || layout || style || paint, as bits (1 layout, 2 paint,
    // 4 size, 8 inline-size, 16 style).
    if p == Contain {
        let mut bits = 0;
        for c in v {
            let b = match kw(c, &["none", "strict", "content", "size", "inline-size", "layout", "style", "paint"])? {
                "none" | "strict" | "content" if v.len() > 1 => return None,
                "none" => 0,
                "strict" => 1 | 2 | 4 | 16,
                "content" => 1 | 2 | 16,
                "layout" => 1,
                "paint" => 2,
                "size" => 4,
                "inline-size" => 8,
                _ => 16,
            };
            if bits & b != 0 || (b & 12 != 0 && bits & 12 != 0) {
                return None;
            }
            bits |= b;
        }
        return if v.is_empty() { None } else { Some(Sv::Int(bits)) };
    }
    // white-space-trim: none | discard-before || discard-after || discard-inner, as bits (1, 2, 4).
    if p == WhiteSpaceTrim {
        let mut bits = 0;
        for c in v {
            let b = match kw(c, &["none", "discard-before", "discard-after", "discard-inner"])? {
                "none" if v.len() == 1 => return Some(Sv::Int(0)),
                "discard-before" => 1,
                "discard-after" => 2,
                "discard-inner" => 4,
                _ => return None,
            };
            if bits & b != 0 {
                return None;
            }
            bits |= b;
        }
        return if v.is_empty() { None } else { Some(Sv::Int(bits)) };
    }
    if matches!(p, CounterReset | CounterSet | CounterIncrement) {
        if let [c] = v
            && kw(c, &["none"]).is_some()
        {
            return Some(Sv::Counters(Vec::new()));
        }
        let mut out: Vec<(String, i32)> = Vec::new();
        for c in v {
            match c {
                Cv::Token(Token::Number(n)) if n.int && !out.is_empty() => out.last_mut().unwrap().1 = n.value as i32,
                _ => {
                    let name = c.ident()?;
                    if matches!(name.to_ascii_lowercase().as_str(), "none" | "initial" | "inherit" | "unset" | "default") {
                        return None;
                    }
                    out.push((String::from(name), if p == CounterIncrement { 1 } else { 0 }));
                }
            }
        }
        return if out.is_empty() { None } else { Some(Sv::Counters(out)) };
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
    if p == BackgroundSize {
        return bg_size(v);
    }
    if (Fill as usize..=VectorEffect as usize).contains(&(p as usize)) {
        return svg_text(p, v).map(Sv::Text);
    }
    if p == Clip {
        // auto | rect(<top>, <right>, <bottom>, <left>), each a length or auto; the commas may be left out, all
        // of them (CSS 2.1 §11.1.2).
        if let [c] = v
            && kw(c, &["auto"]).is_some()
        {
            return Some(Sv::Kw("auto"));
        }
        let [Cv::Function(name, inner)] = v else { return None };
        if !name.eq_ignore_ascii_case("rect") {
            return None;
        }
        let parts: Vec<&Cv> = inner.iter().filter(|c| !c.is_ws()).collect();
        let commas = parts.iter().filter(|c| matches!(c, Cv::Token(Token::Comma))).count();
        let vals: Vec<&Cv> = parts.iter().copied().filter(|c| !matches!(c, Cv::Token(Token::Comma))).collect();
        if vals.len() != 4 || (commas != 0 && commas != 3) {
            return None;
        }
        if commas == 3 && (0..4).any(|i| matches!(parts[2 * i], Cv::Token(Token::Comma))) {
            return None;
        }
        let mut out = [None, None, None, None];
        for (o, c) in out.iter_mut().zip(vals) {
            if kw(c, &["auto"]).is_none() {
                *o = Some(length(c, false)?);
            }
        }
        return Some(Sv::ClipRect(out));
    }
    if p == OverflowClipMargin {
        // <visual-box> || <length [0,∞]> (CSS Overflow 4 §3.3).
        let (mut bx, mut len) = (None, None);
        for c in v {
            if let Some(k) = kw(c, &["content-box", "padding-box", "border-box"]) {
                if bx.replace(k).is_some() {
                    return None;
                }
            } else if let Some(l) = length(c, false).filter(|l| l.v >= 0.0) {
                if len.replace(l).is_some() {
                    return None;
                }
            } else {
                return None;
            }
        }
        if bx.is_none() && len.is_none() {
            return None;
        }
        return Some(Sv::ClipMargin(bx.unwrap_or("padding-box"), len.unwrap_or(Len::px(0.0))));
    }
    if p == BackgroundRepeat {
        // Per axis: 0 repeat, 1 no-repeat, 2 space, 3 round; the value is x * 4 + y.
        let axis = |c: &Cv| kw(c, &["repeat", "no-repeat", "space", "round"]).map(|k| ["repeat", "no-repeat", "space", "round"].iter().position(|x| *x == k).unwrap_or(0) as i32);
        return match v {
            [c] => match kw(c, REPEAT)? {
                "repeat-x" => Some(Sv::Int(1)),
                "repeat-y" => Some(Sv::Int(4)),
                _ => {
                    let a = axis(c)?;
                    Some(Sv::Int(a * 4 + a))
                }
            },
            [a, b] => Some(Sv::Int(axis(a)? * 4 + axis(b)?)),
            _ => None,
        };
    }
    if matches!(p, JustifyContent | AlignItems | AlignSelf | AlignContent | JustifyItems | JustifySelf) {
        return align(p, v);
    }
    match p {
        Transform => return transform_list(v).map(Sv::Transform),
        BorderTopLeftRadius | BorderTopRightRadius | BorderBottomRightRadius | BorderBottomLeftRadius => return radius(v),
        AspectRatio => {
            // auto | <ratio> | auto && <ratio>; <ratio> = <number> [ / <number> ]
            let auto_at = v.iter().position(|c| kw(c, &["auto"]).is_some());
            let rest: Vec<&Cv> = v.iter().enumerate().filter(|(i, _)| Some(*i) != auto_at).map(|(_, c)| *c).collect();
            if rest.is_empty() {
                return auto_at.map(|_| Sv::Kw("auto"));
            }
            if auto_at.is_some_and(|i| i != 0 && i != v.len() - 1) {
                return None;
            }
            let ratio = match rest.as_slice() {
                [a] => number(a)?,
                [a, slash, b] if matches!(slash, Cv::Token(Token::Delim('/'))) => {
                    let (a, b) = (number(a)?, number(b)?);
                    if b == 0.0 { 0.0 } else { a / b }
                }
                _ => return None,
            };
            if ratio < 0.0 || !ratio.is_finite() {
                return None;
            }
            // A degenerate ratio (0) behaves as auto.
            return Some(if ratio == 0.0 { Sv::Kw("auto") } else { Sv::Ratio(ratio, auto_at.is_some()) });
        }
        TransformOrigin => return origin(v),
        Translate => {
            return match v {
                [c] if kw(c, &["none"]).is_some() => Some(Sv::Transform(Vec::new())),
                [x] => Some(Sv::Transform(vec![TFn::Translate(length(x, true)?, Len::ZERO)])),
                [x, y] => Some(Sv::Transform(vec![TFn::Translate(length(x, true)?, length(y, true)?)])),
                [x, y, z] => {
                    length(z, false)?;
                    Some(Sv::Transform(vec![TFn::Translate(length(x, true)?, length(y, true)?)]))
                }
                _ => None,
            };
        }
        Rotate => {
            return match v {
                [c] if kw(c, &["none"]).is_some() => Some(Sv::Transform(Vec::new())),
                [a] => Some(Sv::Transform(vec![TFn::Rotate(angle(a)?)])),
                // An axis and an angle: only the z axis stays 2D.
                [ax, a] if kw(ax, &["z"]).is_some() => Some(Sv::Transform(vec![TFn::Rotate(angle(a)?)])),
                _ => None,
            };
        }
        Scale => {
            return match v {
                [c] if kw(c, &["none"]).is_some() => Some(Sv::Transform(Vec::new())),
                [x] => {
                    let k = factor(x)?;
                    Some(Sv::Transform(vec![TFn::Scale(k, k)]))
                }
                [x, y] | [x, y, _] => Some(Sv::Transform(vec![TFn::Scale(factor(x)?, factor(y)?)])),
                _ => None,
            };
        }
        GridTemplateColumns | GridTemplateRows => {
            if let [c] = v
                && kw(c, &["none"]).is_some()
            {
                return Some(Sv::Tracks(Vec::new()));
            }
            return template_list(v).map(Sv::Tracks);
        }
        GridAutoColumns | GridAutoRows => {
            let mut out = Vec::new();
            for c in v {
                out.push(TrackItem::Size(track_size(c)?));
            }
            return if out.is_empty() { None } else { Some(Sv::Tracks(out)) };
        }
        GridTemplateAreas => return areas(v),
        GridAutoFlow => {
            let (mut dir, mut dense) = (None, false);
            for c in v {
                match kw(c, &["row", "column", "dense"])? {
                    "dense" if !dense => dense = true,
                    d if dir.is_none() && d != "dense" => dir = Some(d),
                    _ => return None,
                }
            }
            let d = dir.unwrap_or("row");
            return Some(Sv::Kw(match (d, dense) {
                ("row", false) => "row",
                ("row", true) => "row dense",
                ("column", false) => "column",
                _ => "column dense",
            }));
        }
        GridRowStart | GridRowEnd | GridColumnStart | GridColumnEnd => return grid_line(v).map(Sv::Line),
        // CSS Grid 3: [row | column] || fill-reverse || track-reverse, kept as one keyword.
        GridLanesDirection => {
            let (mut dir, mut fill, mut track) = (None, false, false);
            for c in v {
                match kw(c, &["row", "column", "fill-reverse", "track-reverse", "normal"])? {
                    "normal" if v.len() == 1 => {}
                    "fill-reverse" if !fill => fill = true,
                    "track-reverse" if !track => track = true,
                    d @ ("row" | "column") if dir.is_none() => dir = Some(d),
                    _ => return None,
                }
            }
            if v.is_empty() {
                return None;
            }
            // Without row / column the direction is `normal`: taken from the templates (CSS Grid 3 §2.3).
            const ALL: [&str; 12] = [
                "column",
                "column fill-reverse",
                "column track-reverse",
                "column fill-reverse track-reverse",
                "row",
                "row fill-reverse",
                "row track-reverse",
                "row fill-reverse track-reverse",
                "normal",
                "normal fill-reverse",
                "normal track-reverse",
                "normal fill-reverse track-reverse",
            ];
            let d = match dir {
                Some("row") => 1,
                Some(_) => 0,
                None => 2,
            };
            let i = d * 4 + fill as usize + track as usize * 2;
            return Some(Sv::Kw(ALL[i]));
        }
        FitTolerance => {
            let [c] = v else { return None };
            if let Some(k) = kw(c, &["normal", "infinite"]) {
                return Some(Sv::Kw(k));
            }
            return length(c, true).filter(|l| l.v >= 0.0).map(Sv::Len);
        }
        // The multi-keyword display (CSS Display 3 §2): <display-outside> || <display-inside> [|| list-item], kept as
        // the single keyword it equals.
        Display if v.len() > 1 => {
            let (mut outer, mut inner, mut item) = (None, None, false);
            for c in v {
                match kw(c, &["block", "inline", "run-in", "flow", "flow-root", "table", "flex", "grid", "grid-lanes", "ruby", "list-item"])? {
                    o @ ("block" | "inline" | "run-in") if outer.is_none() => outer = Some(o),
                    "list-item" if !item => item = true,
                    i if inner.is_none() && !matches!(i, "block" | "inline" | "run-in" | "list-item") => inner = Some(i),
                    _ => return None,
                }
            }
            let inner = inner.unwrap_or("flow");
            let k = match (outer.unwrap_or("block"), inner, item) {
                ("block", "flow" | "flow-root", true) => "list-item",
                (_, _, true) => return None,
                ("block", "flow", _) => "block",
                ("block", "flow-root", _) => "flow-root",
                ("inline", "flow", _) => "inline",
                ("inline", "flow-root", _) => "inline-block",
                ("run-in", "flow", _) => "run-in",
                ("block", "table", _) => "table",
                ("inline", "table", _) => "inline-table",
                ("block", "flex", _) => "flex",
                ("inline", "flex", _) => "inline-flex",
                ("block", "grid", _) => "grid",
                ("inline", "grid", _) => "inline-grid",
                ("block", "grid-lanes", _) => "grid-lanes",
                ("inline", "grid-lanes", _) => "inline-grid-lanes",
                ("inline", "ruby", _) => "ruby",
                _ => return None,
            };
            return Some(Sv::Kw(k));
        }
        _ => {}
    }
    let [c] = v else { return None };
    let c = *c;
    match p {
        Display => kw(c, DISPLAY).map(Sv::Kw),
        Position => kw(c, &["static", "relative", "absolute", "fixed", "sticky"]).map(Sv::Kw),
        Float => kw(c, &["none", "left", "right", "inline-start", "inline-end"]).map(Sv::Kw),
        Clear => kw(c, &["none", "left", "right", "both", "inline-start", "inline-end"]).map(Sv::Kw),
        Top | Right | Bottom | Left => len_or(c, &["auto"], true, false),
        Width | MinWidth | MaxWidth | FlexBasis if matches!(c, Cv::Function(f, _) if f.eq_ignore_ascii_case("fit-content")) => {
            let Cv::Function(_, inner) = c else { return None };
            let args: Vec<&Cv> = inner.iter().filter(|c| !c.is_ws()).collect();
            match args.as_slice() {
                [a] => length(a, true).filter(|l| l.v >= 0.0).map(Sv::FitLen),
                _ => None,
            }
        }
        FlexBasis if matches!(c, Cv::Function(f, _) if f.eq_ignore_ascii_case("stretch")) => {
            let Cv::Function(_, inner) = c else { return None };
            let args: Vec<&Cv> = inner.iter().filter(|c| !c.is_ws()).collect();
            match args.as_slice() {
                [a] => length(a, true).filter(|l| l.v >= 0.0).map(Sv::StretchLen),
                _ => None,
            }
        }
        Width => len_or(c, &["auto", "min-content", "max-content", "fit-content", "stretch", "-webkit-fill-available"], true, true),
        Height => len_or(c, &["auto", "min-content", "max-content", "fit-content", "stretch", "-webkit-fill-available"], true, true),
        MinWidth => len_or(c, &["auto", "min-content", "max-content", "fit-content", "stretch", "-webkit-fill-available"], true, true),
        MinHeight => len_or(c, &["auto", "min-content", "max-content", "fit-content"], true, true),
        MaxWidth => len_or(c, &["none", "min-content", "max-content", "fit-content", "stretch", "-webkit-fill-available"], true, true),
        MaxHeight => len_or(c, &["none", "min-content", "max-content", "fit-content"], true, true),
        MarginTop | MarginRight | MarginBottom | MarginLeft => len_or(c, &["auto"], true, false),
        PaddingTop | PaddingRight | PaddingBottom | PaddingLeft => len_or(c, &[], true, true),
        BorderTopWidth | BorderRightWidth | BorderBottomWidth | BorderLeftWidth => len_or(c, BORDER_WIDTH, false, true),
        BorderTopStyle | BorderRightStyle | BorderBottomStyle | BorderLeftStyle => kw(c, BORDER_STYLE).map(Sv::Kw),
        BorderTopColor | BorderRightColor | BorderBottomColor | BorderLeftColor | Prop::Color | BackgroundColor | TextDecorationColor => {
            color_of(c)
        }
        BoxSizing => kw(c, &["content-box", "border-box"]).map(Sv::Kw),
        UnicodeBidi => kw(c, &["normal", "embed", "isolate", "bidi-override", "isolate-override", "plaintext"]).map(Sv::Kw),
        TransformBox => kw(c, &["content-box", "border-box", "fill-box", "stroke-box", "view-box"]).map(Sv::Kw),
        BackgroundImage | ListStyleImage => {
            if let Some(k) = kw(c, &["none"]) {
                return Some(Sv::Kw(k));
            }
            if let Some(u) = url(c) {
                return Some(Sv::Url(u));
            }
            if let Some(g) = super::gradient::parse(c) {
                return Some(Sv::Gradient(Rc::new(g)));
            }
            // Other gradient forms (conic) and image-set() are later steps: accepted, drawn as no image.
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
        TextAlign => kw(c, &["left", "right", "center", "justify", "start", "end", "match-parent", "-webkit-center", "-moz-center", "-webkit-left", "-webkit-right", "-internal-th-center"]).map(|k| {
            Sv::Kw(match k {
                "-webkit-center" | "-moz-center" => "center",
                "-webkit-left" => "left",
                "-webkit-right" => "right",
                k => k,
            })
        }),
        TextAlignLast => kw(c, &["auto", "left", "right", "center", "justify", "start", "end", "match-parent"]).map(Sv::Kw),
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
        WordBreak => kw(c, &["normal", "break-all", "keep-all", "break-word", "auto-phrase"]).map(Sv::Kw),
        TextWrapMode => kw(c, &["wrap", "nowrap"]).map(Sv::Kw),
        ContainerType => kw(c, &["normal", "size", "inline-size", "scroll-state"]).map(Sv::Kw),
        GridLanesPack => kw(c, &["normal", "dense"]).map(Sv::Kw),
        WhiteSpaceCollapse => kw(c, &["collapse", "discard", "preserve", "preserve-breaks", "preserve-spaces", "break-spaces"]).map(Sv::Kw),
        TextWrapStyle => kw(c, &["auto", "balance", "stable", "pretty"]).map(Sv::Kw),
        LineBreak => kw(c, &["auto", "loose", "normal", "strict", "anywhere"]).map(Sv::Kw),
        TextJustify => kw(c, &["auto", "none", "inter-word", "inter-character", "distribute"]).map(Sv::Kw),
        TabSize => number(c).filter(|n| *n >= 0.0).map(Sv::Num).or_else(|| len_or(c, &[], false, true)),
        BackgroundAttachment => kw(c, &["scroll", "fixed", "local"]).map(Sv::Kw),
        TextOverflow => kw(c, &["clip", "ellipsis"]).map(Sv::Kw),
        FlexDirection => kw(c, &["row", "row-reverse", "column", "column-reverse"]).map(Sv::Kw),
        FlexWrap => kw(c, &["nowrap", "wrap", "wrap-reverse", "balance"]).map(Sv::Kw),
        FlexLineCount => match c {
            Cv::Token(Token::Number(n)) if n.int && n.value >= 1.0 => Some(Sv::Int(n.value as i32)),
            _ => kw(c, &["none"]).map(|_| Sv::Int(0)),
        },
        FlexGrow | FlexShrink => number(c).filter(|n| *n >= 0.0).map(Sv::Num),
        FlexBasis => len_or(c, &["auto", "content", "min-content", "max-content", "fit-content"], true, true),
        Order => integer(c).map(Sv::Int),
        LineClamp | WebkitLineClamp => kw(c, &["none", "auto"]).map(Sv::Kw).or_else(|| integer(c).filter(|n| *n > 0).map(Sv::Int)),
        WebkitBoxOrient => kw(c, &["horizontal", "vertical", "inline-axis", "block-axis"]).map(Sv::Kw),
        RowGap | ColumnGap => len_or(c, &["normal"], true, true),
        _ => None,
    }
}

/// justify-content / align-*: `[safe | unsafe]? <position>`, `[first | last]? baseline`, or a distribution keyword.
/// The keyword list is per property (Box Alignment 3 §5–6); overflow safety only for align-self / justify-self.
fn align(p: Prop, v: &[&Cv]) -> Option<Sv> {
    // `safe` is kept for the self- and content-alignment properties (the overflowing box then aligns to start).
    let safe = matches!(v, [s, _] if kw(s, &["safe"]).is_some());
    let v = match v {
        [s, rest @ ..] if kw(s, &["safe", "unsafe"]).is_some() && rest.len() == 1 => rest,
        _ => v,
    };
    if safe && matches!(p, Prop::AlignSelf | Prop::JustifySelf | Prop::AlignContent | Prop::JustifyContent | Prop::AlignItems) {
        const SAFE: [(&str, &str); 9] = [
            ("center", "safe center"),
            ("start", "safe start"),
            ("end", "safe end"),
            ("flex-start", "safe flex-start"),
            ("flex-end", "safe flex-end"),
            ("self-start", "safe self-start"),
            ("self-end", "safe self-end"),
            ("left", "safe left"),
            ("right", "safe right"),
        ];
        let k = match kw(v.first()?, &["flow-start", "flow-end"]) {
            Some("flow-start") => "flex-start",
            Some(_) => "flex-end",
            None => kw(v.first()?, &SAFE.map(|x| x.0))?,
        };
        return SAFE.iter().find(|x| x.0 == k).map(|x| Sv::Kw(x.1));
    }
    let k = match v {
        // justify-items: legacy [left | right | center] keeps its value; plain `legacy` acts as normal here.
        [c] if p == Prop::JustifyItems && kw(c, &["legacy"]).is_some() => "normal",
        [a, b] if p == Prop::JustifyItems && (kw(a, &["legacy"]).is_some() || kw(b, &["legacy"]).is_some()) => {
            let other = if kw(a, &["legacy"]).is_some() { b } else { a };
            kw(other, &["left", "right", "center"])?
        }
        // flow-start / flow-end align like flex-start / flex-end (in flex and grid-lanes containers).
        [c] if kw(c, &["flow-start"]).is_some() => "flex-start",
        [c] if kw(c, &["flow-end"]).is_some() => "flex-end",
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
        Prop::JustifyItems => !matches!(k, "auto" | "space-between" | "space-around" | "space-evenly"),
        Prop::JustifySelf => !matches!(k, "space-between" | "space-around" | "space-evenly"),
        _ => !matches!(k, "left" | "right" | "space-between" | "space-around" | "space-evenly"),
    };
    ok.then_some(Sv::Kw(k))
}

/// A `<track-breadth>`: length-percentage, flex (`fr`), auto, min-content, max-content.
fn breadth(c: &Cv) -> Option<Breadth> {
    if let Cv::Token(Token::Dimension(n, u)) = c
        && u.eq_ignore_ascii_case("fr")
    {
        return (n.value >= 0.0).then_some(Breadth::Fr(n.value as f32));
    }
    if let Some(k) = kw(c, &["auto", "min-content", "max-content"]) {
        return Some(match k {
            "auto" => Breadth::Auto,
            "min-content" => Breadth::MinContent,
            _ => Breadth::MaxContent,
        });
    }
    length(c, true).filter(|l| l.v >= 0.0).map(Breadth::Len)
}

fn args(inner: &[Cv]) -> Vec<Vec<&Cv>> {
    inner.split(|c| matches!(c, Cv::Token(Token::Comma))).map(|part| part.iter().filter(|c| !c.is_ws()).collect()).collect()
}

fn track_size(c: &Cv) -> Option<TrackSize> {
    match c {
        Cv::Function(f, inner) if f.eq_ignore_ascii_case("minmax") => {
            let a = args(inner);
            let [a0, a1] = a.as_slice() else { return None };
            let ([mn], [mx]) = (a0.as_slice(), a1.as_slice()) else { return None };
            let mn = breadth(mn)?;
            // The minimum cannot be flexible (§7.2).
            if matches!(mn, Breadth::Fr(_)) {
                return None;
            }
            Some(TrackSize::MinMax(mn, breadth(mx)?))
        }
        Cv::Function(f, inner) if f.eq_ignore_ascii_case("fit-content") => {
            let a = args(inner);
            let [a0] = a.as_slice() else { return None };
            let [l] = a0.as_slice() else { return None };
            Some(TrackSize::FitContent(length(l, true)?))
        }
        _ => breadth(c).map(TrackSize::One),
    }
}

fn line_names(c: &Cv) -> Option<Vec<String>> {
    let Cv::Block('[', inner) = c else { return None };
    let mut out = Vec::new();
    for x in inner.iter().filter(|c| !c.is_ws()) {
        let n = x.ident()?;
        if n.eq_ignore_ascii_case("span") || n.eq_ignore_ascii_case("auto") {
            return None;
        }
        out.push(String::from(n));
    }
    Some(out)
}

/// A template list: `subgrid [names]*` (names repeated with `repeat(n, [a] [b])`) or a track list.
fn template_list(v: &[&Cv]) -> Option<Vec<TrackItem>> {
    let Some((first, rest)) = v.split_first() else { return None };
    if kw(first, &["subgrid"]).is_none() {
        return track_list(v, true);
    }
    let mut out = vec![TrackItem::Subgrid];
    for c in rest {
        if let Some(n) = line_names(c) {
            out.push(TrackItem::Names(n));
        } else if let Cv::Function(f, inner) = c
            && f.eq_ignore_ascii_case("repeat")
        {
            let comma = inner.iter().position(|c| matches!(c, Cv::Token(Token::Comma)))?;
            let count: Vec<&Cv> = inner[..comma].iter().filter(|c| !c.is_ws()).collect();
            let mut body = Vec::new();
            for c in inner[comma + 1..].iter().filter(|c| !c.is_ws()) {
                body.push(line_names(c)?);
            }
            match count.as_slice() {
                // auto-fill: as many repetitions as the subgrid's lines leave room for (Grid 2 §9.3).
                [c] if kw(c, &["auto-fill"]).is_some() && !body.is_empty() => {
                    if out.iter().any(|i| matches!(i, TrackItem::Repeat(_, _))) {
                        return None;
                    }
                    out.push(TrackItem::Repeat(RepeatCount::AutoFill, body.into_iter().map(TrackItem::Names).collect()));
                }
                [c] => {
                    let n = integer(c).filter(|n| *n >= 1)? as u32;
                    for _ in 0..n.min(1000) {
                        out.extend(body.iter().cloned().map(TrackItem::Names));
                    }
                }
                _ => return None,
            }
        } else {
            return None;
        }
    }
    Some(out)
}

/// A track list (§7.2): sizes, `[names]` and `repeat()`; `top` allows auto-fill / auto-fit repeats (one at most).
fn track_list(v: &[&Cv], top: bool) -> Option<Vec<TrackItem>> {
    let mut out = Vec::new();
    let mut auto_repeats = 0;
    let mut sizes = 0;
    for c in v {
        if let Some(n) = line_names(c) {
            out.push(TrackItem::Names(n));
        } else if let Cv::Function(f, inner) = c
            && f.eq_ignore_ascii_case("repeat")
        {
            let comma = inner.iter().position(|c| matches!(c, Cv::Token(Token::Comma)))?;
            let count: Vec<&Cv> = inner[..comma].iter().filter(|c| !c.is_ws()).collect();
            let body: Vec<&Cv> = inner[comma + 1..].iter().filter(|c| !c.is_ws()).collect();
            let count = match count.as_slice() {
                [c] if top && kw(c, &["auto-fill"]).is_some() => RepeatCount::AutoFill,
                [c] if top && kw(c, &["auto-fit"]).is_some() => RepeatCount::AutoFit,
                [c] => RepeatCount::Count(integer(c).filter(|n| *n >= 1)? as u32),
                _ => return None,
            };
            if !matches!(count, RepeatCount::Count(_)) {
                auto_repeats += 1;
            }
            let body = track_list(&body, false)?;
            if !body.iter().any(|i| matches!(i, TrackItem::Size(_))) {
                return None;
            }
            out.push(TrackItem::Repeat(count, body));
            sizes += 1;
        } else {
            out.push(TrackItem::Size(track_size(c)?));
            sizes += 1;
        }
    }
    (sizes > 0 && auto_repeats <= 1).then_some(out)
}

/// grid-template-areas: strings of cell names, every row the same length, every area a rectangle (§7.3).
fn areas(v: &[&Cv]) -> Option<Sv> {
    if let [c] = v
        && kw(c, &["none"]).is_some()
    {
        return Some(Sv::Areas(Vec::new()));
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    for c in v {
        let Cv::Token(Token::Str(s)) = c else { return None };
        let row = area_row(s)?;
        if row.is_empty() || rows.first().is_some_and(|r| r.len() != row.len()) {
            return None;
        }
        rows.push(row);
    }
    if rows.is_empty() {
        return None;
    }
    // Every name must cover exactly the rectangle between its first and last cell.
    let mut seen: Vec<&String> = Vec::new();
    for r in &rows {
        for n in r {
            if n == "." || seen.contains(&n) {
                continue;
            }
            seen.push(n);
            let cells: Vec<(usize, usize)> = rows.iter().enumerate().flat_map(|(y, r)| r.iter().enumerate().filter(|(_, m)| *m == n).map(move |(x, _)| (y, x))).collect();
            let (y0, y1) = (cells.iter().map(|c| c.0).min()?, cells.iter().map(|c| c.0).max()?);
            let (x0, x1) = (cells.iter().map(|c| c.1).min()?, cells.iter().map(|c| c.1).max()?);
            if cells.len() != (y1 - y0 + 1) * (x1 - x0 + 1) {
                return None;
            }
        }
    }
    Some(Sv::Areas(rows))
}

/// The cells of one areas string: names, and runs of "." as one null cell.
pub fn area_row(s: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut dots = false;
    let flush = |cur: &mut String, dots: &mut bool, out: &mut Vec<String>| {
        if *dots {
            out.push(String::from("."));
        } else if !cur.is_empty() {
            out.push(core::mem::take(cur));
        }
        cur.clear();
        *dots = false;
    };
    for ch in s.chars() {
        if ch.is_whitespace() {
            flush(&mut cur, &mut dots, &mut out);
        } else if ch == '.' {
            if !cur.is_empty() {
                flush(&mut cur, &mut dots, &mut out);
            }
            dots = true;
        } else if ch.is_alphanumeric() || ch == '-' || ch == '_' || !ch.is_ascii() {
            if dots {
                flush(&mut cur, &mut dots, &mut out);
            }
            cur.push(ch);
        } else {
            return None;
        }
    }
    flush(&mut cur, &mut dots, &mut out);
    Some(out)
}

/// `<grid-line>` (§8.3): auto | <custom-ident> | [<integer> && <custom-ident>?] | [span && [<integer> || <custom-ident>]].
fn grid_line(v: &[&Cv]) -> Option<GridLine> {
    if let [c] = v
        && kw(c, &["auto"]).is_some()
    {
        return Some(GridLine::Auto);
    }
    let (mut span, mut n, mut name) = (false, None, None);
    for c in v {
        if kw(c, &["span"]).is_some() && !span {
            span = true;
        } else if let Some(i) = integer(c).filter(|_| n.is_none()) {
            n = Some(i);
        } else if let Some(id) = c.ident().filter(|_| name.is_none()) {
            if id.eq_ignore_ascii_case("auto") {
                return None;
            }
            name = Some(String::from(id));
        } else {
            return None;
        }
    }
    match (span, n, name) {
        (true, Some(i), nm) if i > 0 => Some(GridLine::Span(i as u32, nm)),
        (true, None, Some(nm)) => Some(GridLine::Span(1, Some(nm))),
        (false, Some(i), nm) if i != 0 => Some(GridLine::Line(i, nm)),
        (false, None, Some(nm)) => Some(GridLine::Name(nm)),
        _ => None,
    }
}

/// grid-row / grid-column / grid-area: up to 2 (4) lines split by "/"; a missing end copies a name, else auto (§8.4).
fn grid_lines_short(v: &[&Cv], props: &[Prop]) -> Option<Vec<(Prop, Sv)>> {
    let parts: Vec<&[&Cv]> = v.split(|c| matches!(c, Cv::Token(Token::Delim('/')))).collect();
    if parts.len() > props.len() {
        return None;
    }
    let mut lines = Vec::new();
    for part in &parts {
        lines.push(grid_line(part)?);
    }
    // The missing ones: grid-area's column-start copies row-start, row-end copies row-start, column-end copies
    // column-start (when it is a bare name); else auto.
    while lines.len() < props.len() {
        let from = if props.len() == 4 { if lines.len() == 3 { 1 } else { 0 } } else { 0 };
        let copy = match &lines[from] {
            GridLine::Name(n) => GridLine::Name(n.clone()),
            _ => GridLine::Auto,
        };
        lines.push(copy);
    }
    Some(props.iter().zip(lines).map(|(p, l)| (*p, Sv::Line(l))).collect())
}

/// grid-template: none | <rows> / <columns> | [ [names]? <string> <track-size>? [names]? ]+ [ / <columns> ]? (§7.4).
fn grid_template(v: &[&Cv]) -> Option<Vec<(Prop, Sv)>> {
    if let [c] = v
        && kw(c, &["none"]).is_some()
    {
        return Some(vec![(GridTemplateRows, Sv::Tracks(Vec::new())), (GridTemplateColumns, Sv::Tracks(Vec::new())), (GridTemplateAreas, Sv::Areas(Vec::new()))]);
    }
    let slash = v.iter().position(|c| matches!(c, Cv::Token(Token::Delim('/'))));
    let (rows, cols) = match slash {
        Some(i) => (&v[..i], Some(&v[i + 1..])),
        None => (v, None),
    };
    let cols = match cols {
        Some(c) => Sv::Tracks(template_list(c)?),
        None => Sv::Tracks(Vec::new()),
    };
    if !rows.iter().any(|c| matches!(c, Cv::Token(Token::Str(_)))) {
        // The plain form: both lists are required.
        slash?;
        return Some(vec![(GridTemplateRows, Sv::Tracks(template_list(rows)?)), (GridTemplateColumns, cols), (GridTemplateAreas, Sv::Areas(Vec::new()))]);
    }
    // The areas form: every string is a row; its size follows it (auto when missing); names around it.
    let mut strings: Vec<&Cv> = Vec::new();
    let mut tracks = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        let c = rows[i];
        if let Some(n) = line_names(c) {
            tracks.push(TrackItem::Names(n));
        } else if matches!(c, Cv::Token(Token::Str(_))) {
            strings.push(c);
            let size = rows.get(i + 1).and_then(|c| track_size(c));
            if size.is_some() {
                i += 1;
            }
            tracks.push(TrackItem::Size(size.unwrap_or(TrackSize::One(Breadth::Auto))));
        } else {
            return None;
        }
        i += 1;
    }
    let areas = areas(&strings)?;
    if let Sv::Tracks(c) = &cols
        && c.iter().any(|i| matches!(i, TrackItem::Repeat(_, _)))
    {
        return None;
    }
    Some(vec![(GridTemplateRows, Sv::Tracks(tracks)), (GridTemplateColumns, cols), (GridTemplateAreas, areas)])
}

/// grid: <grid-template> | <rows> / auto-flow dense? <auto-columns>? | auto-flow dense? <auto-rows>? / <columns> (§7.8).
fn grid_short(v: &[&Cv]) -> Option<Vec<(Prop, Sv)>> {
    let auto_sizes = |part: &[&Cv]| -> Option<Sv> {
        let mut out = Vec::new();
        for c in part {
            out.push(TrackItem::Size(track_size(c)?));
        }
        Some(Sv::Tracks(if out.is_empty() { alloc::vec![TrackItem::Size(TrackSize::One(Breadth::Auto))] } else { out }))
    };
    let default_auto = || Sv::Tracks(alloc::vec![TrackItem::Size(TrackSize::One(Breadth::Auto))]);
    let flow_part = |part: &[&Cv]| -> Option<(bool, usize)> {
        // (dense, how many keywords) when the part starts or ends with auto-flow.
        let mut dense = false;
        let mut n = 0;
        let mut flow = false;
        for c in part.iter().take(2) {
            match kw(c, &["auto-flow", "dense"]) {
                Some("auto-flow") if !flow => flow = true,
                Some("dense") if !dense => dense = true,
                _ => break,
            }
            n += 1;
        }
        flow.then_some((dense, n))
    };
    if let Some(i) = v.iter().position(|c| matches!(c, Cv::Token(Token::Delim('/')))) {
        let (a, b) = (&v[..i], &v[i + 1..]);
        if let Some((dense, n)) = flow_part(a) {
            let flow = if dense { "row dense" } else { "row" };
            return Some(alloc::vec![
                (GridTemplateRows, Sv::Tracks(Vec::new())),
                (GridTemplateColumns, Sv::Tracks(template_list(b)?)),
                (GridTemplateAreas, Sv::Areas(Vec::new())),
                (GridAutoRows, auto_sizes(&a[n..])?),
                (GridAutoColumns, default_auto()),
                (GridAutoFlow, Sv::Kw(flow)),
            ]);
        }
        if let Some((dense, n)) = flow_part(b) {
            let flow = if dense { "column dense" } else { "column" };
            return Some(alloc::vec![
                (GridTemplateRows, Sv::Tracks(template_list(a)?)),
                (GridTemplateColumns, Sv::Tracks(Vec::new())),
                (GridTemplateAreas, Sv::Areas(Vec::new())),
                (GridAutoRows, default_auto()),
                (GridAutoColumns, auto_sizes(&b[n..])?),
                (GridAutoFlow, Sv::Kw(flow)),
            ]);
        }
    }
    let mut out = grid_template(v)?;
    out.push((GridAutoRows, default_auto()));
    out.push((GridAutoColumns, default_auto()));
    out.push((GridAutoFlow, Sv::Kw("row")));
    Some(out)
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

pub fn uses_var(v: &[Cv]) -> bool {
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
const RADII: [Prop; 4] = [BorderTopLeftRadius, BorderTopRightRadius, BorderBottomRightRadius, BorderBottomLeftRadius];

/// One corner radius: horizontal and vertical (a single value is both); non-negative.
fn radius(v: &[&Cv]) -> Option<Sv> {
    let r = |c: &Cv| length(c, true).filter(|l| l.v >= 0.0);
    match v {
        [a] => {
            let a = r(a)?;
            Some(Sv::Pos(a.clone(), a))
        }
        [a, b] => Some(Sv::Pos(r(a)?, r(b)?)),
        _ => None,
    }
}

/// `border-radius`: 1–4 horizontal radii, then optionally `/` and 1–4 vertical ones (CSS Backgrounds 3 §5.3).
fn radius_short(v: &[&Cv]) -> Option<Vec<(Prop, Sv)>> {
    let slash = v.iter().position(|c| matches!(c, Cv::Token(Token::Delim('/'))));
    let (h, vv) = match slash {
        Some(i) => (&v[..i], &v[i + 1..]),
        None => (v, v),
    };
    let (h, vv) = (four(h)?, four(vv)?);
    // four() gives top, right, bottom, left order for sides: for corners the same pattern is tl, tr, br, bl.
    let mut out = Vec::new();
    for k in 0..4 {
        let Sv::Pos(x, _) = radius(&[h[k]])? else { return None };
        let Sv::Pos(y, _) = radius(&[vv[k]])? else { return None };
        out.push((RADII[k], Sv::Pos(x, y)));
    }
    Some(out)
}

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

/// One layer's background-size: `cover`, `contain`, or one or two of `auto` / a non-negative length-percentage.
fn bg_size(v: &[&Cv]) -> Option<Sv> {
    let one = |c: &Cv| -> Option<Option<Len>> {
        if kw(c, &["auto"]).is_some() {
            return Some(None);
        }
        Some(Some(length(c, true).filter(|l| l.v >= 0.0)?))
    };
    match v {
        [c] if kw(c, &["cover", "contain"]).is_some() => kw(c, &["cover", "contain"]).map(Sv::Kw),
        [a] => Some(Sv::Size(one(a)?, None)),
        [a, b] => Some(Sv::Size(one(a)?, one(b)?)),
        _ => None,
    }
}

fn is_comma(c: &Cv) -> bool {
    matches!(c, Cv::Token(Token::Comma))
}

/// One value per layer, or the value alone when there is one layer.
fn per_layer(mut v: Vec<Sv>) -> Sv {
    if v.len() == 1 { v.pop().unwrap_or(Sv::Kw("none")) } else { Sv::Layers(v) }
}

fn background(raw: &[Cv]) -> Option<Vec<(Prop, Sv)>> {
    // Each comma-separated layer sets its image, repeat, position and size; only the last one may hold the color.
    let layers: Vec<&[Cv]> = raw.split(is_comma).collect();
    let mut color = Sv::Color(Color::Rgba(color::Rgba::TRANSPARENT));
    let (mut imgs, mut reps, mut xs, mut ys, mut sizes, mut atts) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (li, layer) in layers.iter().enumerate() {
        let last = li == layers.len() - 1;
        let v: Vec<&Cv> = layer.iter().filter(|c| !c.is_ws()).collect();
        let mut i = 0;
        let mut pos: Vec<&Cv> = Vec::new();
        let mut rep: Vec<&Cv> = Vec::new();
        let (mut img, mut size, mut att) = (Sv::Kw("none"), Sv::Size(None, None), Sv::Kw("scroll"));
        while i < v.len() {
            let c = v[i];
            if matches!(c, Cv::Token(Token::Delim('/'))) {
                // background-size follows the position.
                i += 1;
                let start = i;
                while i < v.len() && i < start + 2 && (length(v[i], true).is_some() || kw(v[i], &["auto", "cover", "contain"]).is_some()) {
                    i += 1;
                }
                size = bg_size(&v[start..i])?;
                continue;
            }
            if last && let Some(col) = color_of(c) {
                color = col;
            } else if let Some(im) = parse_longhand(BackgroundImage, &[c], &[]) {
                img = im;
            } else if kw(c, REPEAT).is_some() {
                rep.push(c);
            } else if let Some(k) = kw(c, &["scroll", "fixed", "local"]) {
                att = Sv::Kw(k);
            } else if kw(c, &["border-box", "padding-box", "content-box", "text"]).is_some() {
            } else if length(c, true).is_some() || kw(c, &["left", "right", "top", "bottom", "center"]).is_some() {
                pos.push(c);
            } else {
                return None;
            }
            i += 1;
        }
        imgs.push(img);
        sizes.push(size);
        atts.push(att);
        reps.push(if rep.is_empty() { Sv::Int(0) } else { parse_longhand(BackgroundRepeat, &rep, &[])? });
        let (x, y) = if pos.is_empty() { (Sv::Len(Len::pct(0.0)), Sv::Len(Len::pct(0.0))) } else { position(&pos)? };
        xs.push(x);
        ys.push(y);
    }
    Some(vec![
        (BackgroundColor, color),
        (BackgroundImage, per_layer(imgs)),
        (BackgroundRepeat, per_layer(reps)),
        (BackgroundPositionX, per_layer(xs)),
        (BackgroundPositionY, per_layer(ys)),
        (BackgroundSize, per_layer(sizes)),
        (BackgroundAttachment, per_layer(atts)),
    ])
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
    if name.starts_with("--") && name.len() > 2 {
        // A custom property: any tokens (leading / trailing white space dropped).
        let a = raw.iter().position(|c| !c.is_ws()).unwrap_or(raw.len());
        let z = raw.iter().rposition(|c| !c.is_ws()).map_or(a, |i| i + 1);
        return Some(vec![(CustomProps, Sv::Custom(Rc::from(name), Rc::from(&raw[a..z])))]);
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
        "background" => vec![BackgroundColor, BackgroundImage, BackgroundRepeat, BackgroundPositionX, BackgroundPositionY, BackgroundSize, BackgroundAttachment],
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
        "border-radius" => RADII.to_vec(),
        "inset-block" => vec![Top, Bottom],
        "inset-inline" => vec![Left, Right],
        "border-block" => vec![BorderTopWidth, BorderTopStyle, BorderTopColor, BorderBottomWidth, BorderBottomStyle, BorderBottomColor],
        "border-inline" => vec![BorderLeftWidth, BorderLeftStyle, BorderLeftColor, BorderRightWidth, BorderRightStyle, BorderRightColor],
        "border-block-start" => vec![BorderTopWidth, BorderTopStyle, BorderTopColor],
        "border-block-end" => vec![BorderBottomWidth, BorderBottomStyle, BorderBottomColor],
        "border-inline-start" => vec![BorderLeftWidth, BorderLeftStyle, BorderLeftColor],
        "border-inline-end" => vec![BorderRightWidth, BorderRightStyle, BorderRightColor],
        "border-block-width" => vec![BorderTopWidth, BorderBottomWidth],
        "border-block-style" => vec![BorderTopStyle, BorderBottomStyle],
        "border-block-color" => vec![BorderTopColor, BorderBottomColor],
        "border-inline-width" => vec![BorderLeftWidth, BorderRightWidth],
        "border-inline-style" => vec![BorderLeftStyle, BorderRightStyle],
        "border-inline-color" => vec![BorderLeftColor, BorderRightColor],
        "border-block-start-width" => vec![BorderTopWidth],
        "border-block-end-width" => vec![BorderBottomWidth],
        "border-inline-start-width" => vec![BorderLeftWidth],
        "border-inline-end-width" => vec![BorderRightWidth],
        "border-block-start-style" => vec![BorderTopStyle],
        "border-block-end-style" => vec![BorderBottomStyle],
        "border-inline-start-style" => vec![BorderLeftStyle],
        "border-inline-end-style" => vec![BorderRightStyle],
        "border-block-start-color" => vec![BorderTopColor],
        "border-block-end-color" => vec![BorderBottomColor],
        "border-inline-start-color" => vec![BorderLeftColor],
        "border-inline-end-color" => vec![BorderRightColor],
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
        "-webkit-box-align" => vec![AlignItems],
        "-webkit-box-pack" => vec![JustifyContent],
        "text-wrap" => vec![TextWrapMode, TextWrapStyle],
        "gap" | "grid-gap" => vec![RowGap, ColumnGap],
        "contain-intrinsic-size" => vec![ContainIntrinsicWidth, ContainIntrinsicHeight],
        "contain-intrinsic-inline-size" => vec![ContainIntrinsicWidth],
        "contain-intrinsic-block-size" => vec![ContainIntrinsicHeight],
        "grid-row-gap" => vec![RowGap],
        "grid-column-gap" => vec![ColumnGap],
        "place-content" => vec![AlignContent, JustifyContent],
        "place-items" => vec![AlignItems, JustifyItems],
        "place-self" => vec![AlignSelf, JustifySelf],
        "item-tolerance" | "flow-tolerance" => vec![FitTolerance],
        "grid-row" => vec![GridRowStart, GridRowEnd],
        "grid-column" => vec![GridColumnStart, GridColumnEnd],
        "grid-area" => vec![GridRowStart, GridColumnStart, GridRowEnd, GridColumnEnd],
        "grid-template" => vec![GridTemplateRows, GridTemplateColumns, GridTemplateAreas],
        "grid" => vec![GridTemplateRows, GridTemplateColumns, GridTemplateAreas, GridAutoRows, GridAutoColumns, GridAutoFlow],
        _ => vec![Prop::from_name(&name).filter(|p| !p.name().starts_with("-cyber"))?],
    };
    // var(): checked at computed-value time, for every longhand the property sets.
    if uses_var(raw) {
        let name: Rc<str> = Rc::from(name.as_str());
        let raw: Rc<[Cv]> = Rc::from(raw);
        return Some(longhands.into_iter().map(|p| (p, Sv::Pending(name.clone(), raw.clone()))).collect());
    }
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
        "border-radius" => radius_short(&v),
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
        "border-top" | "border-right" | "border-bottom" | "border-left" | "border-block-start" | "border-block-end" | "border-inline-start"
        | "border-inline-end" => Some(border_side(&v, longhands[0], longhands[1], longhands[2])?.to_vec()),
        "border-block" | "border-inline" => {
            let a = border_side(&v, longhands[0], longhands[1], longhands[2])?;
            let mut out = a.to_vec();
            for (k, (_, val)) in a.into_iter().enumerate() {
                out.push((longhands[3 + k], val));
            }
            Some(out)
        }
        "border-block-width" | "border-block-style" | "border-block-color" | "border-inline-width" | "border-inline-style"
        | "border-inline-color" | "inset-block" | "inset-inline" => {
            let (a, b) = match v.as_slice() {
                [a] => (*a, *a),
                [a, b] => (*a, *b),
                _ => return None,
            };
            Some(vec![(longhands[0], parse_longhand(longhands[0], &[a], &[])?), (longhands[1], parse_longhand(longhands[1], &[b], &[])?)])
        }
        "background" => background(raw),
        "background-position" => {
            let (mut xs, mut ys) = (Vec::new(), Vec::new());
            for layer in raw.split(is_comma) {
                let v: Vec<&Cv> = layer.iter().filter(|c| !c.is_ws()).collect();
                let (x, y) = position(&v)?;
                xs.push(x);
                ys.push(y);
            }
            Some(vec![(BackgroundPositionX, per_layer(xs)), (BackgroundPositionY, per_layer(ys))])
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
        // The legacy box's alignment, as the flex properties (start / end along the box's own axes).
        "-webkit-box-align" | "-webkit-box-pack" => {
            let [c] = v.as_slice() else { return None };
            let align = name == "-webkit-box-align";
            let k = match kw(c, &["start", "end", "center", "baseline", "stretch", "justify"])? {
                "start" => "flex-start",
                "end" => "flex-end",
                "justify" if !align => "space-between",
                "baseline" | "stretch" if !align => return None,
                "justify" => return None,
                k => k,
            };
            Some(vec![(if align { AlignItems } else { JustifyContent }, Sv::Kw(k))])
        }
        "flex-flow" => {
            let (mut d, mut w) = (None, Vec::new());
            if v.is_empty() || v.len() > 3 {
                return None;
            }
            for c in &v {
                if d.is_none()
                    && let Some(x) = parse_longhand(FlexDirection, &[c], &[])
                {
                    d = Some(x);
                } else {
                    w.push(*c);
                }
            }
            let w = if w.is_empty() { Sv::Kw("nowrap") } else { parse_longhand(FlexWrap, &w, &[])? };
            Some(vec![(FlexDirection, d.unwrap_or(Sv::Kw("row"))), (FlexWrap, w)])
        }
        // text-wrap: <text-wrap-mode> || <text-wrap-style>.
        "text-wrap" => {
            let (mut m, mut st) = (None, None);
            if v.is_empty() || v.len() > 2 {
                return None;
            }
            for c in &v {
                if m.is_none()
                    && let Some(x) = parse_longhand(TextWrapMode, &[c], &[])
                {
                    m = Some(x);
                } else if st.is_none()
                    && let Some(x) = parse_longhand(TextWrapStyle, &[c], &[])
                {
                    st = Some(x);
                } else {
                    return None;
                }
            }
            Some(vec![(TextWrapMode, m.unwrap_or(Sv::Kw("wrap"))), (TextWrapStyle, st.unwrap_or(Sv::Kw("auto")))])
        }
        "gap" | "grid-gap" => {
            let (a, b) = match v.as_slice() {
                [a] => (*a, *a),
                [a, b] => (*a, *b),
                _ => return None,
            };
            Some(vec![(RowGap, parse_longhand(RowGap, &[a], &[])?), (ColumnGap, parse_longhand(ColumnGap, &[b], &[])?)])
        }
        // contain-intrinsic-size: one value for both, or width then height (each may be `auto <length>`).
        "contain-intrinsic-size" => {
            let parts: Vec<&[&Cv]> = match v.as_slice() {
                [a] => alloc::vec![core::slice::from_ref(a), core::slice::from_ref(a)],
                [a, _] if kw(a, &["auto"]).is_some() => alloc::vec![&v[..], &v[..]],
                [_, _] => alloc::vec![&v[..1], &v[1..]],
                [a, _, _] if kw(a, &["auto"]).is_some() => alloc::vec![&v[..2], &v[2..]],
                [_, _, _] => alloc::vec![&v[..1], &v[1..]],
                [_, _, _, _] => alloc::vec![&v[..2], &v[2..]],
                _ => return None,
            };
            Some(vec![(ContainIntrinsicWidth, parse_longhand(ContainIntrinsicWidth, parts[0], &[])?), (ContainIntrinsicHeight, parse_longhand(ContainIntrinsicHeight, parts[1], &[])?)])
        }
        "contain-intrinsic-inline-size" | "contain-intrinsic-block-size" => {
            let p = longhands[0];
            Some(vec![(p, parse_longhand(p, &v, raw)?)])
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
            let (p, q) = (longhands[0], longhands[1]);
            let mut out = vec![(p, parse_longhand(p, first, raw)?)];
            let rest = if v.len() > first.len() { &v[first.len()..] } else { first };
            out.push((q, parse_longhand(q, rest, raw).unwrap_or(Sv::Kw("normal"))));
            Some(out)
        }
        "item-tolerance" | "flow-tolerance" => Some(vec![(FitTolerance, parse_longhand(FitTolerance, &v, raw)?)]),
        "grid-row" | "grid-column" | "grid-area" => grid_lines_short(&v, &longhands),
        "grid-template" => grid_template(&v),
        "grid" => grid_short(&v),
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

/// The index of an SVG painting property in `ComputedStyle::svg`.
pub fn svg_slot(p: Prop) -> Option<usize> {
    (Prop::Fill as usize..=Prop::VectorEffect as usize).contains(&(p as usize)).then(|| p as usize - Prop::Fill as usize)
}

/// The names of the SVG painting properties, in slot order.
pub const SVG_PROPS: [&str; 10] = [
    "fill",
    "stroke",
    "stroke-width",
    "fill-opacity",
    "stroke-opacity",
    "fill-rule",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "vector-effect",
];

/// An SVG painting property's value written the way the SVG attribute takes it (SVG 2 §13, Fill and stroke).
fn svg_text(p: Prop, v: &[&Cv]) -> Option<String> {
    use Prop::*;
    let col = |c: &Cv| -> Option<String> {
        match super::color::parse(c)? {
            super::color::Color::Current => Some(String::from("currentcolor")),
            super::color::Color::Rgba(r) => Some(alloc::format!("rgba({}, {}, {}, {})", r.r, r.g, r.b, r.a)),
        }
    };
    let num = |c: &Cv| -> Option<String> {
        match c {
            Cv::Token(Token::Number(n)) => Some(alloc::format!("{}", n.value)),
            Cv::Token(Token::Percentage(n)) => Some(alloc::format!("{}%", n.value)),
            Cv::Token(Token::Dimension(n, u)) => Some(alloc::format!("{}{}", n.value, u.to_ascii_lowercase())),
            _ => None,
        }
    };
    match p {
        Fill | Stroke => match v {
            [c] if kw(c, &["none"]).is_some() => Some(String::from("none")),
            [c] if super::values::url(c).is_some() => Some(alloc::format!("url({})", super::values::url(c)?)),
            [c, f] if super::values::url(c).is_some() => {
                let fb = if kw(f, &["none"]).is_some() { String::from("none") } else { col(f)? };
                Some(alloc::format!("url({}) {}", super::values::url(c)?, fb))
            }
            [c] => col(c),
            _ => None,
        },
        StrokeWidth | FillOpacity | StrokeOpacity | StrokeMiterlimit => match v {
            [c] => num(c),
            _ => None,
        },
        FillRule => kw(v.first()?, &["nonzero", "evenodd"]).filter(|_| v.len() == 1).map(String::from),
        StrokeLinecap => kw(v.first()?, &["butt", "round", "square"]).filter(|_| v.len() == 1).map(String::from),
        StrokeLinejoin => kw(v.first()?, &["miter", "round", "bevel", "miter-clip", "arcs"]).filter(|_| v.len() == 1).map(String::from),
        VectorEffect => kw(v.first()?, &["none", "non-scaling-stroke", "non-scaling-size", "non-rotation", "fixed-position"])
            .filter(|_| v.len() == 1)
            .map(String::from),
        _ => None,
    }
}
