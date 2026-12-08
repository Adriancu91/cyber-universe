//! The cascade and the computed values (CSS Cascade 4, CSS 2.1 §6): for every element, the declarations of
//! the matching rules are sorted by origin + importance, specificity and order; the winners are computed
//! against the parent's style (inheritance, em / % / keywords); then the CSS 2.1 §9.7 fix-ups.
//! The HTML presentational hints (bgcolor, width, align ...) enter as author rules of specificity 0,
//! as the "Rendering" section of the HTML standard says.

use crate::css::color::{Color, Rgba};
use crate::css::media::Device;
use crate::css::props::{self, Breadth, ContentItem, GridLine, Prop, RepeatCount, Sv, TrackItem, TrackSize, Wide};
use crate::css::selectors::{self, Context, PseudoElement, Simple};
use crate::css::sheet::{Origin, PDecl, Sheet, parse_style_attr};
use crate::css::values::LenCx;
use crate::dom::{Document, NodeData, NodeId, Ns};
use alloc::{collections::BTreeMap, rc::Rc, string::String, vec, vec::Vec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    None,
    Block,
    Inline,
    InlineBlock,
    ListItem,
    Table,
    InlineTable,
    TableRowGroup,
    TableHeaderGroup,
    TableFooterGroup,
    TableRow,
    TableColumnGroup,
    TableColumn,
    TableCell,
    TableCaption,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
    Contents,
    FlowRoot,
}

impl Display {
    /// The boxes inside a table (rows, groups, columns, cells), to which aspect-ratio does not apply.
    pub fn is_table_part(self) -> bool {
        matches!(
            self,
            Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup | Display::TableRow | Display::TableColumnGroup | Display::TableColumn | Display::TableCell
        )
    }

    fn from_kw(k: &str) -> Display {
        match k {
            "none" => Display::None,
            "block" | "run-in" => Display::Block,
            "inline-block" => Display::InlineBlock,
            "list-item" => Display::ListItem,
            "table" => Display::Table,
            "inline-table" => Display::InlineTable,
            "table-row-group" => Display::TableRowGroup,
            "table-header-group" => Display::TableHeaderGroup,
            "table-footer-group" => Display::TableFooterGroup,
            "table-row" => Display::TableRow,
            "table-column-group" => Display::TableColumnGroup,
            "table-column" => Display::TableColumn,
            "table-cell" => Display::TableCell,
            "table-caption" => Display::TableCaption,
            "flex" => Display::Flex,
            "inline-flex" => Display::InlineFlex,
            "grid" | "grid-lanes" => Display::Grid,
            "inline-grid" | "inline-grid-lanes" => Display::InlineGrid,
            "contents" => Display::Contents,
            "flow-root" => Display::FlowRoot,
            // The legacy box: a flex row, or (vertical, settled in `fixup`) a block of its own.
            "-webkit-box" => Display::Flex,
            "-webkit-inline-box" => Display::InlineFlex,
            _ => Display::Inline,
        }
    }
    pub fn is_inline_level(self) -> bool {
        matches!(self, Display::Inline | Display::InlineBlock | Display::InlineTable | Display::InlineFlex | Display::InlineGrid)
    }
    /// CSS 2.1 §9.7 / CSS Display "blockification".
    pub fn blockified(self) -> Display {
        match self {
            Display::Inline | Display::InlineBlock => Display::Block,
            Display::InlineTable => Display::Table,
            Display::InlineFlex => Display::Flex,
            Display::InlineGrid => Display::Grid,
            Display::TableRowGroup
            | Display::TableHeaderGroup
            | Display::TableFooterGroup
            | Display::TableRow
            | Display::TableColumnGroup
            | Display::TableColumn
            | Display::TableCell
            | Display::TableCaption => Display::Block,
            d => d,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlexDirection {
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

impl FlexDirection {
    pub fn is_row(self) -> bool {
        matches!(self, FlexDirection::Row | FlexDirection::RowReverse)
    }
    pub fn is_reverse(self) -> bool {
        matches!(self, FlexDirection::RowReverse | FlexDirection::ColumnReverse)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlexWrap {
    NoWrap,
    Wrap,
    WrapReverse,
}

/// The Box Alignment 3 values the flex properties use (justify-content, align-*).
/// `Left` / `Right` are folded into Start / End (horizontal writing only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Auto,
    Normal,
    Stretch,
    Start,
    End,
    Center,
    FlexStart,
    FlexEnd,
    SelfStart,
    SelfEnd,
    Baseline,
    LastBaseline,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

impl Align {
    fn from_kw(k: &str) -> Align {
        match k.strip_prefix("safe ").unwrap_or(k) {
            "auto" => Align::Auto,
            "stretch" => Align::Stretch,
            "start" | "left" => Align::Start,
            "end" | "right" => Align::End,
            "center" => Align::Center,
            "flex-start" => Align::FlexStart,
            "flex-end" => Align::FlexEnd,
            "self-start" => Align::SelfStart,
            "self-end" => Align::SelfEnd,
            "baseline" => Align::Baseline,
            "last baseline" => Align::LastBaseline,
            "space-between" => Align::SpaceBetween,
            "space-around" => Align::SpaceAround,
            "space-evenly" => Align::SpaceEvenly,
            _ => Align::Normal,
        }
    }
}

/// A computed grid track breadth (lengths in pixels, percentages kept for layout).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CBreadth {
    Lp(Lp),
    Fr(f32),
    Auto,
    MinContent,
    MaxContent,
}

/// A computed track size: (min, max) sizing functions, or fit-content(limit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CTrack {
    MinMax(CBreadth, CBreadth),
    FitContent(Lp),
}

/// A computed track list item.
#[derive(Clone, Debug, PartialEq)]
pub enum CItem {
    Names(Vec<String>),
    Size(CTrack),
    Repeat(RepeatCount, Vec<CItem>),
    Subgrid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Static,
    Relative,
    Absolute,
    Fixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Float {
    None,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clear {
    None,
    Left,
    Right,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderStyle {
    None,
    Hidden,
    Dotted,
    Dashed,
    Solid,
    Double,
    Groove,
    Ridge,
    Inset,
    Outset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Right,
    Center,
    Justify,
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhiteSpace {
    Normal,
    Pre,
    NoWrap,
    PreWrap,
    PreLine,
    BreakSpaces,
}

impl WhiteSpace {
    pub fn collapses_spaces(self) -> bool {
        matches!(self, WhiteSpace::Normal | WhiteSpace::NoWrap | WhiteSpace::PreLine)
    }
    pub fn keeps_newlines(self) -> bool {
        !matches!(self, WhiteSpace::Normal | WhiteSpace::NoWrap)
    }
    pub fn wraps(self) -> bool {
        !matches!(self, WhiteSpace::Pre | WhiteSpace::NoWrap)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    Visible,
    Hidden,
    Scroll,
    Auto,
    Clip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextTransform {
    None,
    Capitalize,
    Uppercase,
    Lowercase,
}

/// background-size: cover, contain, or a width and height (None = auto).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BgSize {
    Cover,
    Contain,
    Lens(Option<Lp>, Option<Lp>),
}

/// The background layers after the first, per property (CSS Backgrounds 3 §2.2): an empty list means the property
/// has one value. The number of layers is the number of images; shorter lists repeat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BgMore {
    pub images: Vec<(Option<Rc<str>>, Option<Rc<CGradient>>)>,
    pub repeat: Vec<(Repeat, Repeat)>,
    pub size: Vec<BgSize>,
    pub pos_x: Vec<Lp>,
    pub pos_y: Vec<Lp>,
}

/// One background layer, as painted.
#[derive(Clone, Debug)]
pub struct BgLayer {
    pub url: Option<Rc<str>>,
    pub gradient: Option<Rc<CGradient>>,
    pub repeat: (Repeat, Repeat),
    pub size: BgSize,
    pub position: (Lp, Lp),
    /// background-attachment: fixed — placed in the viewport, not in the box.
    pub fixed: bool,
}

/// background-repeat on one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Repeat,
    NoRepeat,
    Space,
    Round,
}

/// A computed length-percentage: pixels, or a percentage resolved during layout, or a math expression that
/// still has a percentage in it (`calc(100% - 2em)`, `min(100%, 600px)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lp {
    Px(f32),
    Pct(f32),
    Calc(crate::css::calc::CalcLp),
}

impl Lp {
    pub const ZERO: Lp = Lp::Px(0.0);
    /// Pixels, given the size percentages refer to.
    pub fn resolve(self, base: f32) -> f32 {
        match self {
            Lp::Px(v) => v,
            Lp::Pct(p) => base * p / 100.0,
            Lp::Calc(c) => c.resolve(base),
        }
    }
    /// Pixels when the percentage base is known or not needed.
    pub fn resolve_opt(self, base: Option<f32>) -> Option<f32> {
        match (self, base) {
            (Lp::Px(v), _) => Some(v),
            (_, Some(b)) => Some(self.resolve(b)),
            _ => None,
        }
    }
    /// True when it depends on a percentage.
    pub fn has_pct(self) -> bool {
        !matches!(self, Lp::Px(_))
    }
}

/// A computed gradient.
pub type CGradient = crate::css::gradient::Gradient<Rgba, Lp>;

/// One computed transform step: a translation (percentages refer to the border box) or a matrix
/// [a, b, c, d, e, f] (x' = a·x + c·y + e, y' = b·x + d·y + f).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TOp {
    Translate(Lp, Lp),
    Matrix([f32; 6]),
}

impl ComputedStyle {
    /// The number of lines kept by `line-clamp` (0: as many as fit the height); its legacy `-webkit-` form works only
    /// inside a vertical `-webkit-box`.
    pub fn used_line_clamp(&self) -> Option<u32> {
        if self.line_clamp_legacy && !(self.webkit_box && self.box_orient_vertical) { None } else { self.line_clamp }
    }

    /// Size containment (CSS Contain 2 §3.1): the box is sized as if empty (then given contain-intrinsic-*), in both
    /// axes, or with `inline-size` only in the inline one. (width, height)
    pub fn size_contained(&self) -> (bool, bool) {
        (self.contain & 12 != 0, self.contain & 4 != 0)
    }

    /// True when the box is transformed (it then paints as its own unit).
    pub fn has_transform(&self) -> bool {
        !(self.transform.is_empty() && self.translate.is_empty() && self.rotate.is_empty() && self.scale.is_empty())
    }
}

/// The nearest whole number.
fn libm_round(v: f32) -> f32 {
    crate::font::raster::libm_floor(v + 0.5) as f32
}

fn t_op(f: &crate::css::props::TFn, cx: &LenCx) -> Option<TOp> {
    use crate::css::props::TFn;
    Some(match f {
        TFn::Translate(x, y) => TOp::Translate(len_lp(x, cx)?, len_lp(y, cx)?),
        TFn::Scale(x, y) => TOp::Matrix([*x, 0.0, 0.0, *y, 0.0, 0.0]),
        TFn::Rotate(a) => {
            // Whole quarter turns give exact 0 and ±1 (no rounding noise to make the box non-axis-aligned).
            let clean = |v: f32| if (v - libm_round(v)).abs() < 1e-6 { libm_round(v) } else { v };
            let (s, c) = crate::css::calc::sin_cos(*a);
            let (s, c) = (clean(s), clean(c));
            TOp::Matrix([c, s, -s, c, 0.0, 0.0])
        }
        TFn::Skew(ax, ay) => {
            let tan = |a: f32| {
                let (s, c) = crate::css::calc::sin_cos(a);
                if c == 0.0 { 0.0 } else { s / c }
            };
            TOp::Matrix([1.0, tan(*ay), tan(*ax), 1.0, 0.0, 0.0])
        }
        TFn::Matrix(m) => TOp::Matrix(*m),
    })
}

/// A specified length as a computed length-percentage.
fn len_lp(l: &crate::css::values::Len, cx: &LenCx) -> Option<Lp> {
    if l.is_pct() {
        return Some(Lp::Pct(l.v));
    }
    if let Some(c) = &l.calc {
        return Some(match c.compute(cx)? {
            Err(px) => Lp::Px(px),
            Ok(e) => Lp::Calc(e),
        });
    }
    cx.px(l).map(Lp::Px)
}

/// A specified length in pixels, its percentage taken against `base`.
fn len_px(l: &crate::css::values::Len, cx: &LenCx, base: f32) -> Option<f32> {
    len_lp(l, cx).map(|v| v.resolve(base))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineHeight {
    Normal,
    Number(f32),
    Px(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VerticalAlign {
    Baseline,
    Sub,
    Super,
    TextTop,
    TextBottom,
    Middle,
    Top,
    Bottom,
    Len(Lp),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ComputedStyle {
    pub display: Display,
    pub position: Position,
    pub float: Float,
    pub clear: Clear,
    /// top, right, bottom, left; None = auto.
    pub inset: [Option<Lp>; 4],
    /// None = auto (also for min-content / max-content / fit-content at this step).
    pub width: Option<Lp>,
    /// width / min-width / max-width keywords (CSS Sizing 3 §3.2): 1 min-content, 2 max-content, 3 fit-content, 4 stretch (width only)
    /// (with `fit_limit` for fit-content(<length>)); turned into lengths, or for a block's fit-content its width,
    /// at layout.
    pub width_kw: u8,
    pub min_width_kw: u8,
    /// min-height: 1 min-content, 2 max-content, 3 fit-content (as for width).
    pub min_height_kw: u8,
    pub max_width_kw: u8,
    pub fit_limit: Option<Lp>,
    pub height: Option<Lp>,
    /// height: min-content / max-content / fit-content (1 / 2 / 3): the content height, but not `auto` (the box is
    /// not stretched); 4 stretch: the containing block's definite height, else auto.
    pub height_kw: u8,
    pub min_width: Lp,
    pub min_height: Lp,
    /// None = none.
    pub max_width: Option<Lp>,
    pub max_height: Option<Lp>,
    /// None = auto.
    pub margin: [Option<Lp>; 4],
    pub padding: [Lp; 4],
    /// Used border widths in pixels (0 when the style is none or hidden).
    pub border_width: [f32; 4],
    pub border_style: [BorderStyle; 4],
    pub border_color: [Color; 4],
    pub border_box_sizing: bool,
    /// transform-box: fill-box or stroke-box (an SVG shape's own box) rather than the view box.
    pub transform_fill_box: bool,
    pub color: Rgba,
    pub background_color: Rgba,
    pub background_image: Option<Rc<str>>,
    /// background-image as a gradient (colors and lengths computed).
    pub background_gradient: Option<Rc<CGradient>>,
    /// background-repeat: x, y.
    pub background_repeat: (Repeat, Repeat),
    /// background-attachment: bit i set when layer i is `fixed` (placed in the viewport).
    pub background_fixed: u32,
    pub background_position: (Lp, Lp),
    pub background_size: BgSize,
    /// The layers after the first (None: a single layer).
    pub background_more: Option<Rc<BgMore>>,
    pub font_family: Rc<[String]>,
    pub font_size: f32,
    /// For a font size set by keyword (or inherited from one): its ratio to `medium`, whose size depends on the
    /// family (13px for the generic monospace alone, 16px otherwise, as browsers do); 0 for any other size.
    pub font_kw: f32,
    pub font_weight: u16,
    pub italic: bool,
    pub small_caps: bool,
    pub line_height: LineHeight,
    pub text_align: TextAlign,
    /// text-align-last; `auto` is None.
    pub text_align_last: Option<TextAlign>,
    /// This element's own text-decoration-line bits (props::UNDERLINE ...).
    pub decoration: u8,
    pub decoration_color: Color,
    /// The decorations drawn on this element's text: its own plus those propagated from its ancestors.
    pub decorations_in_effect: u8,
    pub decorations_color: Rgba,
    pub text_indent: Lp,
    pub text_transform: TextTransform,
    pub white_space: WhiteSpace,
    pub vertical_align: VerticalAlign,
    pub list_style_type: &'static str,
    pub list_style_inside: bool,
    pub list_style_image: Option<Rc<str>>,
    pub overflow_x: Overflow,
    /// overflow-clip-margin: the clip's box (0 padding, 1 content, 2 border) and its outset in pixels.
    pub clip_margin: (u8, f32),
    /// clip (absolutely positioned boxes): top, right, bottom, left from the border box's top left corner, in
    /// pixels (None = that edge of the border box). None: auto.
    pub clip_rect: Option<[Option<f32>; 4]>,
    /// The SVG painting properties set by style sheets (fill, stroke…, in `props::SVG_PROPS` order), as text.
    pub svg: Option<Rc<[Option<String>; 10]>>,
    pub overflow_y: Overflow,
    pub visible: bool,
    /// visibility: collapse (a flex item then leaves only a strut, Flexbox §4.4).
    pub collapse: bool,
    pub z_index: Option<i32>,
    pub opacity: f32,
    pub border_collapse: bool,
    pub border_spacing: (f32, f32),
    pub table_layout_fixed: bool,
    pub caption_bottom: bool,
    /// None = normal / none.
    pub content: Option<Rc<[ContentItem]>>,
    pub letter_spacing: f32,
    pub word_spacing: f32,
    pub rtl: bool,
    /// unicode-bidi: 0 normal, 1 embed, 2 isolate, 3 bidi-override, 4 isolate-override, 5 plaintext.
    pub unicode_bidi: u8,
    /// `overflow-wrap: anywhere` (break-word too; `overflow_wrap_min` says whether it narrows min-content).
    pub overflow_wrap_anywhere: bool,
    /// `overflow-wrap: anywhere` alone: its break opportunities count for the min-content width.
    pub overflow_wrap_min: bool,
    pub word_break_all: bool,
    /// `word-break: break-word`: like `overflow-wrap: anywhere`, a word breaks only when it cannot fit otherwise.
    pub word_break_word: bool,
    /// `word-break: keep-all`: no breaks between CJK letters.
    pub word_break_keep: bool,
    /// `word-break: auto-phrase`: keep-all, with breaks between guessed phrases.
    pub word_break_phrase: bool,
    /// `text-wrap-style: balance`.
    pub wrap_balance: bool,
    /// `white-space-trim` bits: 1 discard-before, 2 discard-after, 4 discard-inner.
    pub ws_trim: u8,
    /// `contain` bits (1 layout, 2 paint, 4 size, 8 inline-size, 16 style); only layout / paint containment are
    /// done (a new formatting context).
    pub contain: u8,
    /// `container-type` is not normal (the box is a query container: an independent formatting context).
    pub container: bool,
    /// `line-break: anywhere`: a break opportunity between any two characters, spaces included.
    pub line_break_anywhere: bool,
    /// line-break: loose (CSS Text 3 §5.3: lines may start with some CJK marks).
    pub line_break_loose: bool,
    /// text-justify: none (CSS Text 3 §7.2: justification is turned off).
    pub text_justify_none: bool,
    /// tab-size: a number of spaces, or a length in pixels (true).
    pub tab_size: (f32, bool),
    /// margin-trim bits: 1 block-start, 2 block-end, 4 inline-start, 8 inline-end.
    pub margin_trim: u8,
    pub text_overflow_ellipsis: bool,
    pub quotes: Option<Rc<[(String, String)]>>,
    /// counter-reset / counter-set / counter-increment (CSS Lists 3 §4): (name, value) pairs.
    pub counter_reset: Option<Rc<[(String, i32)]>>,
    pub counter_set: Option<Rc<[(String, i32)]>>,
    pub counter_increment: Option<Rc<[(String, i32)]>>,
    /// min-width / min-height were `auto` (the automatic minimum of flex items, Flexbox §4.5); `min_width` /
    /// `min_height` hold 0 then.
    pub min_width_auto: bool,
    pub min_height_auto: bool,
    pub flex_direction: FlexDirection,
    pub flex_wrap: FlexWrap,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    /// None = auto (also `content` and the intrinsic keywords at this step).
    pub flex_basis: Option<Lp>,
    /// flex-basis: content (the item's content size, whatever its width / height says).
    pub flex_basis_content: bool,
    /// flex-basis: fit-content(L) (1) or stretch(L) (2), with L.
    pub flex_basis_fn: Option<(u8, Lp)>,
    pub order: i32,
    /// `line-clamp` (CSS Overflow 4 §4): the lines kept (0 for `auto`: those that fit the height); the rest of the
    /// content is not shown. `line-clamp` and `-webkit-line-clamp` set it alike, the later one in the cascade winning.
    pub line_clamp: Option<u32>,
    /// `line-clamp: <integer> auto`: no more lines than fit the height either.
    pub line_clamp_auto: bool,
    /// Set by `-webkit-line-clamp`: used only in a `display: -webkit-box` with `-webkit-box-orient: vertical`.
    pub line_clamp_legacy: bool,
    pub webkit_box: bool,
    /// `display: run-in` (computed as block; the box builder merges it into a following block).
    pub run_in: bool,
    pub box_orient_vertical: bool,
    pub justify_content: Align,
    pub align_items: Align,
    pub align_self: Align,
    pub align_content: Align,
    /// None = normal (0 in flex layout).
    pub row_gap: Option<Lp>,
    pub column_gap: Option<Lp>,
    pub justify_items: Align,
    pub justify_self: Align,
    /// grid-template-columns / -rows (empty = none).
    pub grid_columns: Rc<[CItem]>,
    pub grid_rows: Rc<[CItem]>,
    /// grid-template-areas (empty = none).
    pub grid_areas: Rc<[Vec<String>]>,
    pub grid_auto_columns: Rc<[CTrack]>,
    pub grid_auto_rows: Rc<[CTrack]>,
    pub grid_flow_column: bool,
    pub grid_flow_dense: bool,
    /// grid-row-start / -end, grid-column-start / -end.
    pub grid_row: (GridLine, GridLine),
    pub grid_column: (GridLine, GridLine),
    /// display: grid-lanes / inline-grid-lanes (CSS Grid 3); `display` holds Grid / InlineGrid then.
    pub grid_lanes: bool,
    /// grid-lanes-direction: row (else column), fill-reverse, track-reverse.
    pub lanes_row: bool,
    /// `safe` on align-self (bit 1) / justify-self (bit 2); justify-self is `left` (bit 4) / `right` (bit 8).
    pub self_safe: u8,
    /// `safe` on align-content (bit 1) / justify-content (bit 2) / align-items (bit 4); justify-content
    /// is `left` / `right` (bit 8).
    pub content_safe: u8,
    /// grid-lanes-direction without row / column (`normal`): the lane axis comes from the templates.
    pub lanes_dir_normal: bool,
    pub lanes_fill_reverse: bool,
    /// `grid-lanes-pack: dense`.
    pub lanes_dense: bool,
    /// `flex-line-count`: the fewest lines a balanced flex container breaks into (0: none).
    pub flex_line_count: u32,
    /// `flex-wrap: … balance`: a multi-line flex container with lines of even lengths (CSS Flexbox 2).
    pub flex_balance: bool,
    /// contain-intrinsic-width / -height (CSS Sizing 4 §5.2): the size a size-contained box has inside (None: none).
    pub contain_w: Option<f32>,
    pub contain_h: Option<f32>,
    pub lanes_track_reverse: bool,
    /// fit-tolerance: None = normal (1em); Some(Px(inf)) = infinite.
    pub fit_tolerance: Option<Lp>,
    /// transform, then the individual translate / rotate / scale (each empty for none).
    pub transform: Rc<[TOp]>,
    pub translate: Rc<[TOp]>,
    pub rotate: Rc<[TOp]>,
    pub scale: Rc<[TOp]>,
    pub transform_origin: (Lp, Lp),
    /// The custom properties (`--name`), inherited, var() already substituted inside them.
    pub custom: Rc<crate::css::vars::Custom>,
    /// An absolutely positioned box that was inline-level before blockification: its static position follows
    /// the line's text-align (CSS 2.1 §10.3.7, the hypothetical inline box).
    pub abs_inline: bool,
    /// The corner radii (horizontal, vertical): top-left, top-right, bottom-right, bottom-left.
    pub border_radius: [(Lp, Lp); 4],
    /// aspect-ratio: (width / height, `auto` given too); None for auto.
    pub aspect_ratio: Option<(f32, bool)>,
}

const MEDIUM: f32 = 16.0;

impl ComputedStyle {
    pub fn initial() -> ComputedStyle {
        ComputedStyle {
            display: Display::Inline,
            position: Position::Static,
            float: Float::None,
            clear: Clear::None,
            inset: [None; 4],
            width: None,
            width_kw: 0,
            min_width_kw: 0,
            min_height_kw: 0,
            max_width_kw: 0,
            fit_limit: None,
            height: None,
            height_kw: 0,
            min_width: Lp::ZERO,
            min_height: Lp::ZERO,
            max_width: None,
            max_height: None,
            margin: [Some(Lp::ZERO); 4],
            padding: [Lp::ZERO; 4],
            border_width: [3.0; 4],
            border_style: [BorderStyle::None; 4],
            border_color: [Color::Current; 4],
            border_box_sizing: false,
            transform_fill_box: false,
            color: Rgba::BLACK,
            background_color: Rgba::TRANSPARENT,
            background_image: None,
            background_gradient: None,
            background_repeat: (Repeat::Repeat, Repeat::Repeat),
            background_fixed: 0,
            background_position: (Lp::Pct(0.0), Lp::Pct(0.0)),
            background_size: BgSize::Lens(None, None),
            background_more: None,
            font_family: Rc::from(vec![String::from("serif")]),
            font_size: MEDIUM,
            font_kw: 1.0,
            font_weight: 400,
            italic: false,
            small_caps: false,
            line_height: LineHeight::Normal,
            text_align: TextAlign::Start,
            text_align_last: None,
            decoration: 0,
            decoration_color: Color::Current,
            decorations_in_effect: 0,
            decorations_color: Rgba::BLACK,
            text_indent: Lp::ZERO,
            text_transform: TextTransform::None,
            white_space: WhiteSpace::Normal,
            vertical_align: VerticalAlign::Baseline,
            list_style_type: "disc",
            list_style_inside: false,
            list_style_image: None,
            overflow_x: Overflow::Visible,
            clip_margin: (0, 0.0),
            clip_rect: None,
            svg: None,
            overflow_y: Overflow::Visible,
            visible: true,
            collapse: false,
            z_index: None,
            opacity: 1.0,
            border_collapse: false,
            border_spacing: (0.0, 0.0),
            table_layout_fixed: false,
            caption_bottom: false,
            content: None,
            letter_spacing: 0.0,
            word_spacing: 0.0,
            rtl: false,
            unicode_bidi: 0,
            overflow_wrap_anywhere: false,
            overflow_wrap_min: false,
            word_break_all: false,
            word_break_word: false,
            word_break_keep: false,
            word_break_phrase: false,
            wrap_balance: false,
            ws_trim: 0,
            contain: 0,
            container: false,
            line_break_anywhere: false,
            line_break_loose: false,
            text_justify_none: false,
            tab_size: (8.0, false),
            margin_trim: 0,
            text_overflow_ellipsis: false,
            quotes: None,
            counter_reset: None,
            counter_set: None,
            counter_increment: None,
            min_width_auto: true,
            min_height_auto: true,
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::NoWrap,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: None,
            flex_basis_content: false,
            flex_basis_fn: None,
            order: 0,
            line_clamp: None,
            line_clamp_auto: false,
            line_clamp_legacy: false,
            webkit_box: false,
            run_in: false,
            box_orient_vertical: false,
            justify_content: Align::Normal,
            align_items: Align::Normal,
            align_self: Align::Auto,
            align_content: Align::Normal,
            row_gap: None,
            column_gap: None,
            justify_items: Align::Normal,
            justify_self: Align::Auto,
            grid_columns: Rc::from(Vec::new()),
            grid_rows: Rc::from(Vec::new()),
            grid_areas: Rc::from(Vec::new()),
            grid_auto_columns: Rc::from(vec![CTrack::MinMax(CBreadth::Auto, CBreadth::Auto)]),
            grid_auto_rows: Rc::from(vec![CTrack::MinMax(CBreadth::Auto, CBreadth::Auto)]),
            grid_flow_column: false,
            grid_flow_dense: false,
            grid_row: (GridLine::Auto, GridLine::Auto),
            grid_column: (GridLine::Auto, GridLine::Auto),
            grid_lanes: false,
            lanes_row: false,
            self_safe: 0,
            content_safe: 0,
            lanes_dir_normal: true,
            lanes_fill_reverse: false,
            lanes_dense: false,
            flex_line_count: 0,
            flex_balance: false,
            contain_w: None,
            contain_h: None,
            lanes_track_reverse: false,
            fit_tolerance: None,
            custom: Rc::new(alloc::collections::BTreeMap::new()),
            transform: Rc::from([]),
            translate: Rc::from([]),
            rotate: Rc::from([]),
            scale: Rc::from([]),
            transform_origin: (Lp::Pct(50.0), Lp::Pct(50.0)),
            abs_inline: false,
            aspect_ratio: None,
            border_radius: [(Lp::ZERO, Lp::ZERO); 4],
        }
    }

    /// The style a child starts from: the inherited properties copied, the others initial.
    pub fn inherit_from(parent: &ComputedStyle, initial: &ComputedStyle) -> ComputedStyle {
        let mut s = initial.clone();
        for &p in props::ALL {
            if p.inherited() {
                s.copy(p, parent);
            }
        }
        s.decorations_in_effect = parent.decorations_in_effect;
        s.decorations_color = parent.decorations_color;
        s
    }

    /// The used line height in pixels.
    pub fn line_height_px(&self) -> f32 {
        match self.line_height {
            LineHeight::Normal => self.font_size * 1.2,
            LineHeight::Number(n) => self.font_size * n,
            LineHeight::Px(p) => p,
        }
    }

    pub fn resolve(&self, c: Color) -> Rgba {
        match c {
            Color::Current => self.color,
            Color::Rgba(r) => r,
        }
    }

    /// Whether a grid-lanes container's lanes are rows (CSS Grid 3 §2.3): asked for, or with `normal`, when only
    /// grid-template-rows is given.
    pub fn lanes_rows(&self) -> bool {
        if self.lanes_dir_normal { self.grid_columns.is_empty() && !self.grid_rows.is_empty() } else { self.lanes_row }
    }

    pub fn is_positioned(&self) -> bool {
        self.position != Position::Static
    }

    pub fn is_out_of_flow(&self) -> bool {
        self.float != Float::None || matches!(self.position, Position::Absolute | Position::Fixed)
    }

    /// Copies one property's computed value from `src`.
    fn copy(&mut self, p: Prop, src: &ComputedStyle) {
        use Prop::*;
        let side = |p: Prop, first: Prop| p as usize - first as usize;
        match p {
            Display => {
                self.display = src.display;
                self.grid_lanes = src.grid_lanes;
                self.webkit_box = src.webkit_box;
                self.run_in = src.run_in;
            }
            Position => self.position = src.position,
            Float => self.float = src.float,
            Clear => self.clear = src.clear,
            Top | Right | Bottom | Left => self.inset[side(p, Top)] = src.inset[side(p, Top)],
            Width => {
                self.width = src.width;
                self.width_kw = src.width_kw;
                self.fit_limit = src.fit_limit;
            }
            Height => {
                self.height = src.height;
                self.height_kw = src.height_kw;
            }
            MinWidth => {
                self.min_width = src.min_width;
                self.min_width_auto = src.min_width_auto;
                self.min_width_kw = src.min_width_kw;
            }
            MinHeight => {
                self.min_height = src.min_height;
                self.min_height_auto = src.min_height_auto;
                self.min_height_kw = src.min_height_kw;
            }
            MaxWidth => {
                self.max_width = src.max_width;
                self.max_width_kw = src.max_width_kw;
            }
            MaxHeight => self.max_height = src.max_height,
            MarginTop | MarginRight | MarginBottom | MarginLeft => self.margin[side(p, MarginTop)] = src.margin[side(p, MarginTop)],
            PaddingTop | PaddingRight | PaddingBottom | PaddingLeft => self.padding[side(p, PaddingTop)] = src.padding[side(p, PaddingTop)],
            BorderTopWidth | BorderRightWidth | BorderBottomWidth | BorderLeftWidth => {
                self.border_width[side(p, BorderTopWidth)] = src.border_width[side(p, BorderTopWidth)]
            }
            BorderTopStyle | BorderRightStyle | BorderBottomStyle | BorderLeftStyle => {
                self.border_style[side(p, BorderTopStyle)] = src.border_style[side(p, BorderTopStyle)]
            }
            BorderTopColor | BorderRightColor | BorderBottomColor | BorderLeftColor => {
                self.border_color[side(p, BorderTopColor)] = src.border_color[side(p, BorderTopColor)]
            }
            BoxSizing => self.border_box_sizing = src.border_box_sizing,
            UnicodeBidi => self.unicode_bidi = src.unicode_bidi,
            TransformBox => self.transform_fill_box = src.transform_fill_box,
            Prop::Color => self.color = src.color,
            BackgroundColor => self.background_color = src.background_color,
            BackgroundImage => {
                self.background_image = src.background_image.clone();
                self.background_gradient = src.background_gradient.clone();
                self.set_more(|m| &mut m.images, src.more().map(|m| m.images.clone()).unwrap_or_default());
            }
            BackgroundAttachment => self.background_fixed = src.background_fixed,
            BackgroundRepeat => {
                self.background_repeat = src.background_repeat;
                self.set_more(|m| &mut m.repeat, src.more().map(|m| m.repeat.clone()).unwrap_or_default());
            }
            BackgroundSize => {
                self.background_size = src.background_size;
                self.set_more(|m| &mut m.size, src.more().map(|m| m.size.clone()).unwrap_or_default());
            }
            BackgroundPositionX => {
                self.background_position.0 = src.background_position.0;
                self.set_more(|m| &mut m.pos_x, src.more().map(|m| m.pos_x.clone()).unwrap_or_default());
            }
            BackgroundPositionY => {
                self.background_position.1 = src.background_position.1;
                self.set_more(|m| &mut m.pos_y, src.more().map(|m| m.pos_y.clone()).unwrap_or_default());
            }
            FontFamily => self.font_family = src.font_family.clone(),
            FontSize => {
                self.font_size = src.font_size;
                self.font_kw = src.font_kw;
            }
            FontWeight => self.font_weight = src.font_weight,
            FontStyle => self.italic = src.italic,
            FontVariant => self.small_caps = src.small_caps,
            LineHeight => self.line_height = src.line_height,
            TextAlign => self.text_align = src.text_align,
            TextAlignLast => self.text_align_last = src.text_align_last,
            TextDecorationLine => self.decoration = src.decoration,
            TextDecorationColor => self.decoration_color = src.decoration_color,
            TextIndent => self.text_indent = src.text_indent,
            TextTransform => self.text_transform = src.text_transform,
            WhiteSpace => self.white_space = src.white_space,
            VerticalAlign => self.vertical_align = src.vertical_align,
            ListStyleType => self.list_style_type = src.list_style_type,
            ListStylePosition => self.list_style_inside = src.list_style_inside,
            ListStyleImage => self.list_style_image = src.list_style_image.clone(),
            OverflowX => self.overflow_x = src.overflow_x,
            OverflowClipMargin => self.clip_margin = src.clip_margin,
            Clip => self.clip_rect = src.clip_rect,
            Fill | Stroke | StrokeWidth | FillOpacity | StrokeOpacity | FillRule | StrokeLinecap | StrokeLinejoin | StrokeMiterlimit | VectorEffect => {
                let i = props::svg_slot(p).unwrap_or(0);
                let v = src.svg.as_ref().and_then(|s| s[i].clone());
                self.set_svg(i, v);
            }
            OverflowY => self.overflow_y = src.overflow_y,
            Visibility => {
                self.visible = src.visible;
                self.collapse = src.collapse;
            }
            ZIndex => self.z_index = src.z_index,
            Opacity => self.opacity = src.opacity,
            BorderCollapse => self.border_collapse = src.border_collapse,
            BorderSpacingH => self.border_spacing.0 = src.border_spacing.0,
            BorderSpacingV => self.border_spacing.1 = src.border_spacing.1,
            TableLayout => self.table_layout_fixed = src.table_layout_fixed,
            CaptionSide => self.caption_bottom = src.caption_bottom,
            Content => self.content = src.content.clone(),
            LetterSpacing => self.letter_spacing = src.letter_spacing,
            WordSpacing => self.word_spacing = src.word_spacing,
            Direction => self.rtl = src.rtl,
            Cursor => {}
            OverflowWrap => {
                self.overflow_wrap_anywhere = src.overflow_wrap_anywhere;
                self.overflow_wrap_min = src.overflow_wrap_min;
            }
            WordBreak => {
                self.word_break_all = src.word_break_all;
                self.word_break_word = src.word_break_word;
                self.word_break_keep = src.word_break_keep;
                self.word_break_phrase = src.word_break_phrase;
            }
            LineBreak => {
                self.line_break_anywhere = src.line_break_anywhere;
                self.line_break_loose = src.line_break_loose;
            }
            TextJustify => self.text_justify_none = src.text_justify_none,
            TabSize => self.tab_size = src.tab_size,
            MarginTrim => self.margin_trim = src.margin_trim,
            TextWrapStyle => self.wrap_balance = src.wrap_balance,
            WhiteSpaceTrim => self.ws_trim = src.ws_trim,
            Contain => self.contain = src.contain,
            GridLanesPack => self.lanes_dense = src.lanes_dense,
            FlexLineCount => self.flex_line_count = src.flex_line_count,
            ContainIntrinsicWidth => self.contain_w = src.contain_w,
            ContainIntrinsicHeight => self.contain_h = src.contain_h,
            ContainerType => self.container = src.container,
            WhiteSpaceCollapse => self.white_space = src.white_space,
            TextWrapMode => self.white_space = src.white_space,
            TextOverflow => self.text_overflow_ellipsis = src.text_overflow_ellipsis,
            Quotes => self.quotes = src.quotes.clone(),
            CounterReset => self.counter_reset = src.counter_reset.clone(),
            CounterSet => self.counter_set = src.counter_set.clone(),
            CounterIncrement => self.counter_increment = src.counter_increment.clone(),
            FlexDirection => self.flex_direction = src.flex_direction,
            FlexWrap => {
                self.flex_wrap = src.flex_wrap;
                self.flex_balance = src.flex_balance;
            }
            FlexGrow => self.flex_grow = src.flex_grow,
            FlexShrink => self.flex_shrink = src.flex_shrink,
            FlexBasis => {
                self.flex_basis = src.flex_basis;
                self.flex_basis_content = src.flex_basis_content;
                self.flex_basis_fn = src.flex_basis_fn;
            }
            Order => self.order = src.order,
            LineClamp | WebkitLineClamp => {
                self.line_clamp = src.line_clamp;
                self.line_clamp_auto = src.line_clamp_auto;
                self.line_clamp_legacy = src.line_clamp_legacy;
            }
            WebkitBoxOrient => self.box_orient_vertical = src.box_orient_vertical,
            JustifyContent => {
                self.justify_content = src.justify_content;
                self.content_safe = (self.content_safe & !10) | (src.content_safe & 10);
            }
            AlignItems => {
                self.align_items = src.align_items;
                self.content_safe = (self.content_safe & !4) | (src.content_safe & 4);
            }
            AlignSelf => {
                self.align_self = src.align_self;
                self.self_safe = (self.self_safe & !1) | (src.self_safe & 1);
            }
            AlignContent => {
                self.align_content = src.align_content;
                self.content_safe = (self.content_safe & !1) | (src.content_safe & 1);
            }
            RowGap => self.row_gap = src.row_gap,
            ColumnGap => self.column_gap = src.column_gap,
            JustifyItems => self.justify_items = src.justify_items,
            JustifySelf => {
                self.justify_self = src.justify_self;
                self.self_safe = (self.self_safe & !14) | (src.self_safe & 14);
            }
            GridTemplateColumns => self.grid_columns = src.grid_columns.clone(),
            GridTemplateRows => self.grid_rows = src.grid_rows.clone(),
            GridTemplateAreas => self.grid_areas = src.grid_areas.clone(),
            GridAutoColumns => self.grid_auto_columns = src.grid_auto_columns.clone(),
            GridAutoRows => self.grid_auto_rows = src.grid_auto_rows.clone(),
            GridAutoFlow => {
                self.grid_flow_column = src.grid_flow_column;
                self.grid_flow_dense = src.grid_flow_dense;
            }
            GridRowStart => self.grid_row.0 = src.grid_row.0.clone(),
            GridRowEnd => self.grid_row.1 = src.grid_row.1.clone(),
            GridColumnStart => self.grid_column.0 = src.grid_column.0.clone(),
            GridColumnEnd => self.grid_column.1 = src.grid_column.1.clone(),
            GridLanesDirection => {
                self.lanes_row = src.lanes_row;
                self.lanes_dir_normal = src.lanes_dir_normal;
                self.lanes_fill_reverse = src.lanes_fill_reverse;
                self.lanes_track_reverse = src.lanes_track_reverse;
            }
            FitTolerance => self.fit_tolerance = src.fit_tolerance,
            CustomProps => self.custom = src.custom.clone(),
            Transform => self.transform = src.transform.clone(),
            Translate => self.translate = src.translate.clone(),
            Rotate => self.rotate = src.rotate.clone(),
            Scale => self.scale = src.scale.clone(),
            TransformOrigin => self.transform_origin = src.transform_origin,
            AspectRatio => self.aspect_ratio = src.aspect_ratio,
            BorderTopLeftRadius | BorderTopRightRadius | BorderBottomRightRadius | BorderBottomLeftRadius => {
                let k = side(p, BorderTopLeftRadius);
                self.border_radius[k] = src.border_radius[k];
            }
        }
    }

    /// Applies one specified value (already checked by the property's grammar).
    fn more(&self) -> Option<&BgMore> {
        self.background_more.as_deref()
    }

    /// Sets one property's later background layers (dropping the whole record when no property has any).
    fn set_svg(&mut self, i: usize, v: Option<String>) {
        if v.is_none() && self.svg.as_ref().is_none_or(|s| s[i].is_none()) {
            return;
        }
        let m = Rc::make_mut(self.svg.get_or_insert_with(Default::default));
        m[i] = v;
        if m.iter().all(Option::is_none) {
            self.svg = None;
        }
    }

    /// An SVG painting property (by its name) when a style sheet set it, as SVG text.
    pub fn svg_prop(&self, name: &str) -> Option<&str> {
        let i = props::SVG_PROPS.iter().position(|n| *n == name)?;
        self.svg.as_ref()?[i].as_deref()
    }

    fn set_more<T>(&mut self, field: impl Fn(&mut BgMore) -> &mut Vec<T>, v: Vec<T>) {
        if v.is_empty() && self.background_more.is_none() {
            return;
        }
        let m = Rc::make_mut(self.background_more.get_or_insert_with(Default::default));
        *field(m) = v;
        if *m == BgMore::default() {
            self.background_more = None;
        }
    }

    /// The background layers, the top one first (CSS Backgrounds 3 §2.2): one per image, the other lists repeated
    /// to that length.
    pub fn background_layers(&self) -> Vec<BgLayer> {
        let more = self.more();
        let n = 1 + more.map_or(0, |m| m.images.len());
        let pick = |first: &dyn Fn() -> BgLayer, i: usize| -> BgLayer {
            let mut l = first();
            if i == 0 {
                return l;
            }
            let Some(m) = more else { return l };
            let nth = |len: usize| i % (len + 1);
            (l.url, l.gradient) = m.images[i - 1].clone();
            if let k @ 1.. = nth(m.repeat.len()) {
                l.repeat = m.repeat[k - 1];
            }
            if let k @ 1.. = nth(m.size.len()) {
                l.size = m.size[k - 1];
            }
            if let k @ 1.. = nth(m.pos_x.len()) {
                l.position.0 = m.pos_x[k - 1];
            }
            if let k @ 1.. = nth(m.pos_y.len()) {
                l.position.1 = m.pos_y[k - 1];
            }
            l.fixed = self.background_fixed >> i.min(31) & 1 != 0;
            l
        };
        let first = || BgLayer {
            url: self.background_image.clone(),
            gradient: self.background_gradient.clone(),
            repeat: self.background_repeat,
            size: self.background_size,
            position: self.background_position,
            fixed: self.background_fixed & 1 != 0,
        };
        (0..n).map(|i| pick(&first, i)).collect()
    }

    /// Whether any background layer has an image.
    pub fn has_background_image(&self) -> bool {
        self.background_image.is_some()
            || self.background_gradient.is_some()
            || self.more().is_some_and(|m| m.images.iter().any(|(u, g)| u.is_some() || g.is_some()))
    }

    fn apply(&mut self, p: Prop, v: &Sv, parent: &ComputedStyle, cx: &LenCx) {
        use Prop::*;
        let lp = |v: &Sv| -> Option<Lp> {
            match v {
                Sv::Len(l) => len_lp(l, cx),
                _ => None,
            }
        };
        let kw = |v: &Sv| if let Sv::Kw(k) = v { *k } else { "" };
        let side = |p: Prop, first: Prop| p as usize - first as usize;
        match p {
            Display => {
                self.display = crate::style::Display::from_kw(kw(v));
                self.grid_lanes = kw(v).ends_with("grid-lanes");
                self.webkit_box = kw(v).starts_with("-webkit-");
                self.run_in = kw(v) == "run-in";
            }
            GridLanesDirection => {
                let k = kw(v);
                self.lanes_row = k.starts_with("row");
                self.lanes_dir_normal = k.is_empty() || k.starts_with("normal");
                self.lanes_fill_reverse = k.contains("fill-reverse");
                self.lanes_track_reverse = k.contains("track-reverse");
            }
            // Resolved before the other properties, in `compute`.
            CustomProps => {}
            Transform | Translate | Rotate | Scale => {
                let ops: Rc<[TOp]> = match v {
                    Sv::Transform(list) => list.iter().filter_map(|f| t_op(f, cx)).collect(),
                    _ => Rc::from([]),
                };
                match p {
                    Transform => self.transform = ops,
                    Translate => self.translate = ops,
                    Rotate => self.rotate = ops,
                    _ => self.scale = ops,
                }
            }
            AspectRatio => self.aspect_ratio = if let Sv::Ratio(r, a) = v { Some((*r, *a)) } else { None },
            BorderTopLeftRadius | BorderTopRightRadius | BorderBottomRightRadius | BorderBottomLeftRadius => {
                let k = side(p, BorderTopLeftRadius);
                self.border_radius[k] = match v {
                    Sv::Pos(x, y) => (len_lp(x, cx).unwrap_or(Lp::ZERO), len_lp(y, cx).unwrap_or(Lp::ZERO)),
                    _ => (Lp::ZERO, Lp::ZERO),
                };
            }
            TransformOrigin => {
                if let Sv::Pos(x, y) = v {
                    self.transform_origin = (len_lp(x, cx).unwrap_or(Lp::ZERO), len_lp(y, cx).unwrap_or(Lp::ZERO));
                }
            }
            FitTolerance => {
                self.fit_tolerance = match v {
                    Sv::Kw("infinite") => Some(Lp::Px(f32::INFINITY)),
                    _ => lp(v),
                }
            }
            Position => {
                self.position = match kw(v) {
                    "relative" | "sticky" => crate::style::Position::Relative,
                    "absolute" => crate::style::Position::Absolute,
                    "fixed" => crate::style::Position::Fixed,
                    _ => crate::style::Position::Static,
                }
            }
            Float => {
                self.float = match kw(v) {
                    "left" | "inline-start" => crate::style::Float::Left,
                    "right" | "inline-end" => crate::style::Float::Right,
                    _ => crate::style::Float::None,
                }
            }
            Clear => {
                self.clear = match kw(v) {
                    "left" | "inline-start" => crate::style::Clear::Left,
                    "right" | "inline-end" => crate::style::Clear::Right,
                    "both" => crate::style::Clear::Both,
                    _ => crate::style::Clear::None,
                }
            }
            Top | Right | Bottom | Left => self.inset[side(p, Top)] = lp(v),
            Width => {
                self.width = lp(v);
                self.width_kw = size_kw(v);
                self.fit_limit = if let Sv::FitLen(l) = v { len_lp(l, cx) } else { None };
            }
            Height => {
                self.height = lp(v);
                self.height_kw = size_kw(v);
            }
            MinWidth => {
                self.min_width = lp(v).unwrap_or(Lp::ZERO);
                self.min_width_auto = kw(v) == "auto";
                self.min_width_kw = size_kw(v);
            }
            MinHeight => {
                self.min_height = lp(v).unwrap_or(Lp::ZERO);
                self.min_height_auto = kw(v) == "auto";
                self.min_height_kw = size_kw(v).min(3);
            }
            MaxWidth => {
                self.max_width = lp(v);
                self.max_width_kw = size_kw(v);
            }
            MaxHeight => self.max_height = lp(v),
            MarginTop | MarginRight | MarginBottom | MarginLeft => self.margin[side(p, MarginTop)] = lp(v),
            PaddingTop | PaddingRight | PaddingBottom | PaddingLeft => self.padding[side(p, PaddingTop)] = lp(v).unwrap_or(Lp::ZERO),
            BorderTopWidth | BorderRightWidth | BorderBottomWidth | BorderLeftWidth => {
                self.border_width[side(p, BorderTopWidth)] = match kw(v) {
                    "thin" => 1.0,
                    "medium" => 3.0,
                    "thick" => 5.0,
                    _ => match lp(v) {
                        Some(Lp::Px(x)) => x,
                        _ => 3.0,
                    },
                }
            }
            BorderTopStyle | BorderRightStyle | BorderBottomStyle | BorderLeftStyle => {
                self.border_style[side(p, BorderTopStyle)] = match kw(v) {
                    "hidden" => BorderStyle::Hidden,
                    "dotted" => BorderStyle::Dotted,
                    "dashed" => BorderStyle::Dashed,
                    "solid" => BorderStyle::Solid,
                    "double" => BorderStyle::Double,
                    "groove" => BorderStyle::Groove,
                    "ridge" => BorderStyle::Ridge,
                    "inset" => BorderStyle::Inset,
                    "outset" => BorderStyle::Outset,
                    _ => BorderStyle::None,
                }
            }
            BorderTopColor | BorderRightColor | BorderBottomColor | BorderLeftColor => {
                if let Sv::Color(c) = v {
                    self.border_color[side(p, BorderTopColor)] = *c;
                }
            }
            BoxSizing => self.border_box_sizing = kw(v) == "border-box",
            UnicodeBidi => self.unicode_bidi = ["normal", "embed", "isolate", "bidi-override", "isolate-override", "plaintext"].iter().position(|k| *k == kw(v)).unwrap_or(0) as u8,
            TransformBox => self.transform_fill_box = matches!(kw(v), "fill-box" | "stroke-box"),
            Prop::Color => {
                if let Sv::Color(c) = v {
                    self.color = parent.resolve(*c);
                }
            }
            BackgroundColor => {
                if let Sv::Color(c) = v {
                    // currentcolor is resolved after `color` (applied first).
                    self.background_color = self.resolve(*c);
                }
            }
            BackgroundImage => {
                let current = self.color;
                let one = |v: &Sv| -> (Option<Rc<str>>, Option<Rc<CGradient>>) {
                    let url = if let Sv::Url(u) = v { Some(Rc::from(u.as_str())) } else { None };
                    let gradient = match v {
                        Sv::Gradient(g) => g
                            .map(
                                |c| match c {
                                    crate::css::color::Color::Current => current,
                                    crate::css::color::Color::Rgba(c) => *c,
                                },
                                |l| len_lp(l, cx),
                            )
                            .map(Rc::new),
                        _ => None,
                    };
                    (url, gradient)
                };
                let (first, rest) = layers(v);
                (self.background_image, self.background_gradient) = one(first);
                self.set_more(|m| &mut m.images, rest.iter().map(one).collect());
            }
            BackgroundSize => {
                let one = |v: &Sv| match v {
                    Sv::Kw("cover") => BgSize::Cover,
                    Sv::Kw("contain") => BgSize::Contain,
                    Sv::Size(a, b) => {
                        let f = |l: &Option<crate::css::values::Len>| l.as_ref().and_then(|l| len_lp(l, cx));
                        BgSize::Lens(f(a), f(b))
                    }
                    _ => BgSize::Lens(None, None),
                };
                let (first, rest) = layers(v);
                self.background_size = one(first);
                self.set_more(|m| &mut m.size, rest.iter().map(one).collect());
            }
            BackgroundAttachment => {
                let (first, rest) = layers(v);
                // A shorter list repeats over the layers.
                let list: Vec<&Sv> = core::iter::once(first).chain(rest).collect();
                self.background_fixed = (0..32).filter(|i| kw(list[i % list.len()]) == "fixed").fold(0, |m, i| m | 1 << i);
            }
            BackgroundRepeat => {
                let one = |v: &Sv| {
                    let code = if let Sv::Int(c) = v { *c } else { 0 };
                    let axis = |k: i32| match k {
                        1 => Repeat::NoRepeat,
                        2 => Repeat::Space,
                        3 => Repeat::Round,
                        _ => Repeat::Repeat,
                    };
                    (axis(code / 4), axis(code % 4))
                };
                let (first, rest) = layers(v);
                self.background_repeat = one(first);
                self.set_more(|m| &mut m.repeat, rest.iter().map(one).collect());
            }
            BackgroundPositionX | BackgroundPositionY => {
                let one = |v: &Sv| match kw(v) {
                    "left" | "top" => Lp::Pct(0.0),
                    "center" => Lp::Pct(50.0),
                    "right" | "bottom" => Lp::Pct(100.0),
                    _ => lp(v).unwrap_or(Lp::ZERO),
                };
                let (first, rest) = layers(v);
                let rest = rest.iter().map(one).collect();
                if p == BackgroundPositionX {
                    self.background_position.0 = one(first);
                    self.set_more(|m| &mut m.pos_x, rest);
                } else {
                    self.background_position.1 = one(first);
                    self.set_more(|m| &mut m.pos_y, rest);
                }
            }
            FontFamily => {
                if let Sv::Families(f) = v {
                    self.font_family = Rc::from(f.clone());
                }
            }
            FontSize => {} // computed first, in `compute`
            FontWeight => {
                let pw = parent.font_weight;
                self.font_weight = match (v, kw(v)) {
                    (_, "normal") => 400,
                    (_, "bold") => 700,
                    (_, "bolder") => match pw {
                        0..350 => 400,
                        350..550 => 700,
                        _ => 900,
                    },
                    (_, "lighter") => match pw {
                        0..550 => 100,
                        550..750 => 400,
                        _ => 700,
                    },
                    (Sv::Num(n), _) => *n as u16,
                    _ => 400,
                }
            }
            FontStyle => self.italic = kw(v) != "normal",
            FontVariant => self.small_caps = kw(v) == "small-caps",
            LineHeight => {
                self.line_height = match v {
                    Sv::Num(n) => crate::style::LineHeight::Number(*n),
                    Sv::Len(l) => crate::style::LineHeight::Px(len_px(l, cx, self.font_size).unwrap_or(0.0)),
                    _ => crate::style::LineHeight::Normal,
                }
            }
            TextAlign => self.text_align = align_kw(kw(v), parent).unwrap_or(crate::style::TextAlign::Start),
            TextAlignLast => self.text_align_last = align_kw(kw(v), parent),
            TextDecorationLine => self.decoration = if let Sv::Int(b) = v { *b as u8 } else { 0 },
            TextDecorationColor => {
                if let Sv::Color(c) = v {
                    self.decoration_color = *c;
                }
            }
            TextIndent => self.text_indent = lp(v).unwrap_or(Lp::ZERO),
            TextTransform => {
                self.text_transform = match kw(v) {
                    "capitalize" => crate::style::TextTransform::Capitalize,
                    "uppercase" => crate::style::TextTransform::Uppercase,
                    "lowercase" => crate::style::TextTransform::Lowercase,
                    _ => crate::style::TextTransform::None,
                }
            }
            WhiteSpace => {
                self.white_space = match kw(v) {
                    "pre" => crate::style::WhiteSpace::Pre,
                    "nowrap" => crate::style::WhiteSpace::NoWrap,
                    "pre-wrap" => crate::style::WhiteSpace::PreWrap,
                    "pre-line" => crate::style::WhiteSpace::PreLine,
                    "break-spaces" => crate::style::WhiteSpace::BreakSpaces,
                    _ => crate::style::WhiteSpace::Normal,
                }
            }
            VerticalAlign => {
                self.vertical_align = match kw(v) {
                    "sub" => crate::style::VerticalAlign::Sub,
                    "super" => crate::style::VerticalAlign::Super,
                    "text-top" => crate::style::VerticalAlign::TextTop,
                    "text-bottom" => crate::style::VerticalAlign::TextBottom,
                    "middle" => crate::style::VerticalAlign::Middle,
                    "top" => crate::style::VerticalAlign::Top,
                    "bottom" => crate::style::VerticalAlign::Bottom,
                    "baseline" => crate::style::VerticalAlign::Baseline,
                    _ => match v {
                        // A percentage refers to the line height.
                        Sv::Len(l) if l.is_pct() || l.unit == crate::css::values::Unit::Calc => {
                            crate::style::VerticalAlign::Len(Lp::Px(len_px(l, cx, self.line_height_px()).unwrap_or(0.0)))
                        }
                        _ => crate::style::VerticalAlign::Len(lp(v).unwrap_or(Lp::ZERO)),
                    },
                }
            }
            ListStyleType => self.list_style_type = kw(v),
            ListStylePosition => self.list_style_inside = kw(v) == "inside",
            ListStyleImage => self.list_style_image = if let Sv::Url(u) = v { Some(Rc::from(u.as_str())) } else { None },
            OverflowX | OverflowY => {
                let o = match kw(v) {
                    "hidden" => Overflow::Hidden,
                    "scroll" => Overflow::Scroll,
                    "auto" => Overflow::Auto,
                    "clip" => Overflow::Clip,
                    _ => Overflow::Visible,
                };
                if p == OverflowX {
                    self.overflow_x = o;
                } else {
                    self.overflow_y = o;
                }
            }
            Fill | Stroke | StrokeWidth | FillOpacity | StrokeOpacity | FillRule | StrokeLinecap | StrokeLinejoin | StrokeMiterlimit | VectorEffect => {
                if let Sv::Text(t) = v {
                    self.set_svg(props::svg_slot(p).unwrap_or(0), Some(t.clone()));
                }
            }
            Clip => {
                self.clip_rect = match v {
                    Sv::ClipRect(r) => Some(r.clone().map(|l| l.and_then(|l| len_lp(&l, cx)).map(|l| l.resolve(0.0)))),
                    _ => None,
                }
            }
            OverflowClipMargin => {
                self.clip_margin = match v {
                    Sv::ClipMargin(b, l) => (
                        match *b {
                            "content-box" => 1,
                            "border-box" => 2,
                            _ => 0,
                        },
                        len_lp(l, cx).map_or(0.0, |l| l.resolve(0.0)).max(0.0),
                    ),
                    _ => (0, 0.0),
                }
            }
            Visibility => {
                self.visible = kw(v) == "visible";
                self.collapse = kw(v) == "collapse";
            }
            ZIndex => self.z_index = if let Sv::Int(i) = v { Some(*i) } else { None },
            Opacity => self.opacity = if let Sv::Num(n) = v { n.clamp(0.0, 1.0) } else { 1.0 },
            BorderCollapse => self.border_collapse = kw(v) == "collapse",
            BorderSpacingH => self.border_spacing.0 = lp(v).map_or(0.0, |l| l.resolve(0.0)),
            BorderSpacingV => self.border_spacing.1 = lp(v).map_or(0.0, |l| l.resolve(0.0)),
            TableLayout => self.table_layout_fixed = kw(v) == "fixed",
            CaptionSide => self.caption_bottom = kw(v) == "bottom",
            Content => self.content = if let Sv::Content(c) = v { Some(Rc::from(c.clone())) } else { None },
            LetterSpacing => self.letter_spacing = lp(v).map_or(0.0, |l| l.resolve(self.font_size)),
            WordSpacing => self.word_spacing = lp(v).map_or(0.0, |l| l.resolve(self.font_size)),
            Direction => self.rtl = kw(v) == "rtl",
            Cursor => {}
            OverflowWrap => {
                self.overflow_wrap_anywhere = kw(v) != "normal";
                self.overflow_wrap_min = kw(v) == "anywhere";
            }
            WordBreak => {
                self.word_break_all = kw(v) == "break-all";
                self.word_break_word = kw(v) == "break-word";
                self.word_break_keep = matches!(kw(v), "keep-all" | "auto-phrase");
                self.word_break_phrase = kw(v) == "auto-phrase";
            }
            LineBreak => {
                self.line_break_anywhere = kw(v) == "anywhere";
                self.line_break_loose = kw(v) == "loose";
            }
            TextJustify => self.text_justify_none = kw(v) == "none",
            MarginTrim => self.margin_trim = if let Sv::Int(i) = v { *i as u8 } else { 0 },
            TextWrapStyle => self.wrap_balance = kw(v) == "balance",
            WhiteSpaceTrim => self.ws_trim = if let Sv::Int(i) = v { *i as u8 } else { 0 },
            Contain => self.contain = if let Sv::Int(i) = v { *i as u8 } else { 0 },
            GridLanesPack => self.lanes_dense = kw(v) == "dense",
            FlexLineCount => self.flex_line_count = if let Sv::Int(i) = v { (*i).max(0) as u32 } else { 0 },
            ContainerType => self.container = matches!(kw(v), "size" | "inline-size"),
            // white-space-collapse is kept in white-space with the wrapping (discard and preserve-spaces are not
            // done: they keep the current value).
            WhiteSpaceCollapse => {
                use crate::style::WhiteSpace as W;
                let wraps = self.white_space.wraps();
                self.white_space = match kw(v) {
                    "collapse" if wraps => W::Normal,
                    "collapse" => W::NoWrap,
                    "preserve" if wraps => W::PreWrap,
                    "preserve" => W::Pre,
                    "preserve-breaks" => W::PreLine,
                    "break-spaces" => W::BreakSpaces,
                    _ => self.white_space,
                };
            }
            // text-wrap-mode is kept in white-space (which is its shorthand, with the collapsing part).
            TextWrapMode => {
                use crate::style::WhiteSpace as W;
                self.white_space = match (kw(v), self.white_space) {
                    ("nowrap", W::Normal) => W::NoWrap,
                    ("nowrap", W::PreWrap | W::BreakSpaces) => W::Pre,
                    ("wrap", W::NoWrap) => W::Normal,
                    ("wrap", W::Pre) => W::PreWrap,
                    (_, w) => w,
                };
            }
            TabSize => {
                self.tab_size = match v {
                    Sv::Num(n) => (*n, false),
                    _ => (lp(v).map_or(0.0, |l| l.resolve(self.font_size)).max(0.0), true),
                }
            }
            TextOverflow => self.text_overflow_ellipsis = kw(v) == "ellipsis",
            CounterReset | CounterSet | CounterIncrement => {
                let c = if let Sv::Counters(c) = v { (!c.is_empty()).then(|| Rc::from(c.clone())) } else { None };
                match p {
                    CounterReset => self.counter_reset = c,
                    CounterSet => self.counter_set = c,
                    _ => self.counter_increment = c,
                }
            }
            Quotes => {
                self.quotes = match v {
                    Sv::Quotes(q) => Some(Rc::from(q.clone())),
                    Sv::Kw("none") => Some(Rc::from(Vec::new())),
                    _ => None,
                }
            }
            FlexDirection => {
                self.flex_direction = match kw(v) {
                    "row-reverse" => crate::style::FlexDirection::RowReverse,
                    "column" => crate::style::FlexDirection::Column,
                    "column-reverse" => crate::style::FlexDirection::ColumnReverse,
                    _ => crate::style::FlexDirection::Row,
                }
            }
            FlexWrap => {
                self.flex_balance = kw(v).ends_with("balance");
                self.flex_wrap = match kw(v) {
                    "wrap" => crate::style::FlexWrap::Wrap,
                    "wrap-reverse" => crate::style::FlexWrap::WrapReverse,
                    "wrap-reverse balance" => crate::style::FlexWrap::WrapReverse,
                    "balance" => crate::style::FlexWrap::Wrap,
                    _ => crate::style::FlexWrap::NoWrap,
                }
            }
            FlexGrow => self.flex_grow = if let Sv::Num(n) = v { *n } else { 0.0 },
            FlexShrink => self.flex_shrink = if let Sv::Num(n) = v { *n } else { 1.0 },
            FlexBasis => {
                self.flex_basis = lp(v);
                self.flex_basis_content = matches!(v, Sv::Kw("content"));
                self.flex_basis_fn = match v {
                    Sv::FitLen(l) => len_lp(l, cx).map(|l| (1, l)),
                    Sv::StretchLen(l) => len_lp(l, cx).map(|l| (2, l)),
                    _ => None,
                };
            }
            Order => self.order = if let Sv::Int(i) = v { *i } else { 0 },
            // `auto` is kept as 0: as many lines as the height allows.
            LineClamp | WebkitLineClamp => {
                self.line_clamp = match v {
                    Sv::Int(i) => Some(i.unsigned_abs()),
                    Sv::Kw("auto") => Some(0),
                    _ => None,
                };
                self.line_clamp_auto = matches!(v, Sv::Int(i) if *i < 0);
                self.line_clamp_legacy = p == WebkitLineClamp;
            }
            WebkitBoxOrient => self.box_orient_vertical = matches!(kw(v), "vertical" | "block-axis"),
            JustifyContent => {
                self.justify_content = Align::from_kw(kw(v));
                let k = kw(v);
                let lr = matches!(k.strip_prefix("safe ").or(k.strip_prefix("unsafe ")).unwrap_or(k), "left" | "right");
                self.content_safe = (self.content_safe & !10) | ((k.starts_with("safe ") as u8) << 1) | ((lr as u8) << 3);
            }
            AlignItems => {
                self.align_items = Align::from_kw(kw(v));
                self.content_safe = (self.content_safe & !4) | ((kw(v).starts_with("safe ") as u8) << 2);
            }
            AlignSelf => {
                self.align_self = Align::from_kw(kw(v));
                self.self_safe = (self.self_safe & !1) | kw(v).starts_with("safe ") as u8;
            }
            AlignContent => {
                self.align_content = Align::from_kw(kw(v));
                self.content_safe = (self.content_safe & !1) | kw(v).starts_with("safe ") as u8;
            }
            ContainIntrinsicWidth | ContainIntrinsicHeight => {
                let px = match v {
                    Sv::Len(_) => match lp(v) {
                        Some(Lp::Px(x)) => Some(x),
                        _ => None,
                    },
                    _ => None,
                };
                if p == ContainIntrinsicWidth { self.contain_w = px } else { self.contain_h = px }
            }
            RowGap => self.row_gap = lp(v),
            ColumnGap => self.column_gap = lp(v),
            JustifyItems => self.justify_items = Align::from_kw(kw(v)),
            JustifySelf => {
                let k = kw(v);
                let phys = match k.strip_prefix("safe ").or(k.strip_prefix("unsafe ")).unwrap_or(k) {
                    "left" => 4,
                    "right" => 8,
                    _ => 0,
                };
                self.justify_self = Align::from_kw(k);
                self.self_safe = (self.self_safe & !14) | ((k.starts_with("safe ") as u8) << 1) | phys;
            }
            GridTemplateColumns | GridTemplateRows => {
                let list: Rc<[CItem]> = if let Sv::Tracks(t) = v { Rc::from(t.iter().map(|i| c_item(i, cx)).collect::<Vec<_>>()) } else { Rc::from(Vec::new()) };
                if p == GridTemplateColumns {
                    self.grid_columns = list;
                } else {
                    self.grid_rows = list;
                }
            }
            GridTemplateAreas => self.grid_areas = if let Sv::Areas(a) = v { Rc::from(a.clone()) } else { Rc::from(Vec::new()) },
            GridAutoColumns | GridAutoRows => {
                let mut list: Vec<CTrack> = Vec::new();
                if let Sv::Tracks(t) = v {
                    for i in t {
                        if let TrackItem::Size(sz) = i {
                            list.push(c_track(sz, cx));
                        }
                    }
                }
                if list.is_empty() {
                    list.push(CTrack::MinMax(CBreadth::Auto, CBreadth::Auto));
                }
                if p == GridAutoColumns {
                    self.grid_auto_columns = Rc::from(list);
                } else {
                    self.grid_auto_rows = Rc::from(list);
                }
            }
            GridAutoFlow => {
                let k = kw(v);
                self.grid_flow_column = k.starts_with("column");
                self.grid_flow_dense = k.ends_with("dense");
            }
            GridRowStart | GridRowEnd | GridColumnStart | GridColumnEnd => {
                let l = if let Sv::Line(l) = v { l.clone() } else { GridLine::Auto };
                match p {
                    GridRowStart => self.grid_row.0 = l,
                    GridRowEnd => self.grid_row.1 = l,
                    GridColumnStart => self.grid_column.0 = l,
                    _ => self.grid_column.1 = l,
                }
            }
        }
    }
}

/// The font size for `font-size: v`, given the parent's.
/// A text-align keyword; `match-parent` is the parent's alignment with start / end made physical by its
/// direction, `auto` (text-align-last) None.
fn align_kw(k: &str, parent: &ComputedStyle) -> Option<TextAlign> {
    Some(match k {
        "left" => TextAlign::Left,
        "right" => TextAlign::Right,
        "center" => TextAlign::Center,
        "justify" => TextAlign::Justify,
        "end" => TextAlign::End,
        "start" => TextAlign::Start,
        // The header cells' default: centred unless an ancestor set an alignment (HTML §15.3.8).
        "-internal-th-center" => if parent.text_align == TextAlign::Start { TextAlign::Center } else { parent.text_align },
        "match-parent" => match (parent.text_align, parent.rtl) {
            (TextAlign::Start, false) | (TextAlign::End, true) => TextAlign::Left,
            (TextAlign::Start, true) | (TextAlign::End, false) => TextAlign::Right,
            (a, _) => a,
        },
        _ => return None,
    })
}

/// The size of `medium` for a family list: 13px for the generic monospace alone (CSS Fonts 4 §2.5 leaves it to
/// the browser; they all do this), 16px otherwise.
fn medium_of(family: &[String]) -> f32 {
    if family.len() == 1 && family[0].eq_ignore_ascii_case("monospace") { 13.0 } else { MEDIUM }
}

fn font_size(v: &Sv, parent: f32, cx: &LenCx) -> f32 {
    match v {
        Sv::Kw(k) => match *k {
            "xx-small" => 9.0,
            "x-small" => 10.0,
            "small" => 13.0,
            "medium" => MEDIUM,
            "large" => 18.0,
            "x-large" => 24.0,
            "xx-large" => 32.0,
            "xxx-large" => 48.0,
            "larger" => parent * 1.2,
            "smaller" => parent / 1.2,
            _ => parent,
        },
        Sv::Len(l) => {
            // em / ex / ch and percentages refer to the parent's font size here.
            let pc = LenCx { font_size: parent, ..*cx };
            len_px(l, &pc, parent).unwrap_or(parent)
        }
        _ => parent,
    }
}

// ---------------------------------------------------------------- the cascade

/// One rule selector in the index.
#[derive(Clone, Copy)]
struct Entry {
    sheet: u16,
    rule: u32,
    sel: u16,
    /// Global order of the rule (for "later wins").
    order: u32,
}

#[derive(Default)]
struct Index {
    by_id: BTreeMap<String, Vec<Entry>>,
    by_class: BTreeMap<String, Vec<Entry>>,
    by_tag: BTreeMap<String, Vec<Entry>>,
    other: Vec<Entry>,
}

/// The styles of a document: one per element (and per generated pseudo-element), shared when equal.
pub struct Styles {
    /// For every DOM node: its element style (None for non-elements and display: none subtrees still get one).
    pub of: Vec<Option<Rc<ComputedStyle>>>,
    /// ::before / ::after / ::marker / ::first-letter / ::first-line styles, by (node, which: 0 to 4).
    pub pseudo: BTreeMap<(NodeId, u8), Rc<ComputedStyle>>,
}

impl Styles {
    pub fn get(&self, id: NodeId) -> Option<&Rc<ComputedStyle>> {
        self.of.get(id).and_then(|s| s.as_ref())
    }
    pub fn before(&self, id: NodeId) -> Option<&Rc<ComputedStyle>> {
        self.pseudo.get(&(id, 0))
    }
    pub fn after(&self, id: NodeId) -> Option<&Rc<ComputedStyle>> {
        self.pseudo.get(&(id, 1))
    }
    pub fn marker(&self, id: NodeId) -> Option<&Rc<ComputedStyle>> {
        self.pseudo.get(&(id, 2))
    }
    pub fn first_letter(&self, id: NodeId) -> Option<&Rc<ComputedStyle>> {
        self.pseudo.get(&(id, 3))
    }
    pub fn first_line(&self, id: NodeId) -> Option<&Rc<ComputedStyle>> {
        self.pseudo.get(&(id, 4))
    }
}

/// The browser's default style sheet.
pub fn ua_sheet() -> Sheet {
    Sheet::parse(include_str!("css/ua.css"), Origin::UserAgent)
}

/// Cascade levels, low to high (CSS Cascade 4 §6.1).
const UA_NORMAL: u8 = 0;
const HINTS: u8 = 1;
const AUTHOR_NORMAL: u8 = 2;
const STYLE_ATTR: u8 = 3;
const AUTHOR_IMPORTANT: u8 = 4;
const STYLE_ATTR_IMPORTANT: u8 = 5;
const UA_IMPORTANT: u8 = 6;

pub struct Styler<'a> {
    pub doc: &'a Document,
    pub sheets: &'a [Sheet],
    pub device: Device,
    pub cx: Context,
    active: Vec<Vec<bool>>,
    index: Index,
}

fn key_of(c: &selectors::Compound) -> (u8, Option<&str>) {
    let mut best: (u8, Option<&str>) = (0, None);
    for s in &c.simple {
        match s {
            Simple::Id(i) => return (3, Some(i)),
            Simple::Class(k) if best.0 < 2 => best = (2, Some(k)),
            Simple::Type(t) if best.0 < 1 => best = (1, Some(t)),
            _ => {}
        }
    }
    best
}

impl<'a> Styler<'a> {
    pub fn new(doc: &'a Document, sheets: &'a [Sheet], device: Device, cx: Context) -> Styler<'a> {
        let active: Vec<Vec<bool>> = sheets.iter().map(|s| s.active(&device)).collect();
        let mut index = Index::default();
        let mut order = 0u32;
        for (si, sh) in sheets.iter().enumerate() {
            for (ri, r) in sh.rules.iter().enumerate() {
                order += 1;
                if !active[si][ri] {
                    continue;
                }
                for (sel_i, sel) in r.selectors.iter().enumerate() {
                    let e = Entry { sheet: si as u16, rule: ri as u32, sel: sel_i as u16, order };
                    match key_of(sel.compounds.last().unwrap()) {
                        (3, Some(k)) => index.by_id.entry(k.into()).or_default().push(e),
                        (2, Some(k)) => index.by_class.entry(k.into()).or_default().push(e),
                        (1, Some(k)) => index.by_tag.entry(k.into()).or_default().push(e),
                        _ => index.other.push(e),
                    }
                }
            }
        }
        Styler { doc, sheets, device, cx, active, index }
    }

    /// Index sizes: selectors keyed by id, class, tag, and the rest (tried on every element).
    pub fn index_stats(&self) -> [usize; 4] {
        let n = |m: &BTreeMap<String, Vec<Entry>>| m.values().map(|v| v.len()).sum();
        [n(&self.index.by_id), n(&self.index.by_class), n(&self.index.by_tag), self.index.other.len()]
    }

    /// Matching (level, specificity, order, sheet, rule, pseudo-element) for an element.
    fn matched(&self, id: NodeId, filter: Option<&selectors::AncestorFilter>) -> Vec<(u32, u32, u16, u32, Option<PseudoElement>)> {
        let doc = self.doc;
        let e = doc.element(id).unwrap();
        let mut cands: Vec<Entry> = Vec::new();
        if let Some(i) = e.attr("id")
            && let Some(v) = self.index.by_id.get(i)
        {
            cands.extend_from_slice(v);
        }
        if let Some(cl) = e.attr("class") {
            let mut seen: Vec<&str> = Vec::new();
            for c in cl.split_ascii_whitespace() {
                if seen.contains(&c) {
                    continue;
                }
                seen.push(c);
                if let Some(v) = self.index.by_class.get(c) {
                    cands.extend_from_slice(v);
                }
            }
        }
        let tag = if e.ns == Ns::Html { e.name.to_ascii_lowercase() } else { e.name.clone() };
        if let Some(v) = self.index.by_tag.get(&tag) {
            cands.extend_from_slice(v);
        }
        if e.ns != Ns::Html
            && let Some(v) = self.index.by_tag.get(&e.name.to_ascii_lowercase())
            && e.name.to_ascii_lowercase() != tag
        {
            cands.extend_from_slice(v);
        }
        cands.extend_from_slice(&self.index.other);
        let mut out = Vec::new();
        for c in cands {
            let sel = &self.sheets[c.sheet as usize].rules[c.rule as usize].selectors[c.sel as usize];
            let ok = match filter {
                Some(f) => selectors::matches_filtered(doc, id, sel, &self.cx, f),
                None => selectors::matches(doc, id, sel, &self.cx),
            };
            if ok {
                out.push((c.order, sel.specificity, c.sheet, c.rule, sel.pseudo_element));
            }
        }
        out
    }

    /// Computes every element's style.
    pub fn run(&self) -> Styles {
        let doc = self.doc;
        let mut styles = Styles { of: vec![None; doc.nodes.len()], pseudo: BTreeMap::new() };
        let root_fs = MEDIUM;
        // Style sharing: same parent style + same matched rules + no hints / style attribute → same style.
        let mut cache: BTreeMap<(usize, Vec<u32>), Rc<ComputedStyle>> = BTreeMap::new();
        let mut root_font_size = root_fs;
        let init = ComputedStyle::initial();
        // The filter only works when ids and classes compare exactly (not in quirks mode).
        let mut filter = (doc.quirks != crate::dom::Quirks::Full).then(selectors::AncestorFilter::default);
        enum Step {
            Enter(NodeId, Rc<ComputedStyle>),
            Exit(NodeId),
        }
        let root_style = Rc::new(init.clone());
        let mut stack: Vec<Step> = doc.children(Document::ROOT).iter().rev().map(|&k| Step::Enter(k, root_style.clone())).collect();
        while let Some(step) = stack.pop() {
            let (k, parent) = match step {
                Step::Exit(k) => {
                    if let Some(f) = filter.as_mut() {
                        f.element(doc, k, false);
                    }
                    continue;
                }
                Step::Enter(k, p) => (k, p),
            };
            {
                let NodeData::Element(e) = &doc.nodes[k].data else { continue };
                let matched = self.matched(k, filter.as_ref());

                let hints = presentational_hints(doc, k);
                let style_attr = if e.ns == Ns::Html || e.ns == Ns::Svg { e.attr("style").map(parse_style_attr) } else { None };
                let shareable = hints.is_empty() && style_attr.is_none() && matched.iter().all(|m| m.4.is_none());
                let key = (Rc::as_ptr(&parent) as usize, matched.iter().map(|m| m.0).collect::<Vec<u32>>());
                let is_root = doc.parent(k) == Some(Document::ROOT);
                let st = if shareable && !is_root && let Some(s) = cache.get(&key) {
                    s.clone()
                } else {
                    let decls = self.sorted_decls(&matched, None, &hints, style_attr.as_deref());
                    let mut s = compute(&decls, &parent, &init, root_font_size, &self.device);
                    fixup(&mut s, is_root, &parent);
                    if is_root {
                        root_font_size = s.font_size;
                    }
                    let s = Rc::new(s);
                    if shareable {
                        cache.insert(key, s.clone());
                    }
                    // Pseudo-elements.
                    for (which, pe) in
                        [(0u8, PseudoElement::Before), (1, PseudoElement::After), (2, PseudoElement::Marker), (3, PseudoElement::FirstLetter), (4, PseudoElement::FirstLine)]
                    {
                        if !matched.iter().any(|m| m.4 == Some(pe)) {
                            continue;
                        }
                        let decls = self.sorted_decls(&matched, Some(pe), &[], None);
                        let mut ps = compute(&decls, &s, &init, root_font_size, &self.device);
                        fixup(&mut ps, false, &s);
                        if which < 2 && ps.content.is_none() {
                            continue;
                        }
                        if which == 3 {
                            // An inline box, or a float (CSS 2.1 §5.12.2): never positioned.
                            ps.display = if ps.float == crate::style::Float::None { Display::Inline } else { Display::Block };
                            ps.position = Position::Static;
                        }
                        if which == 4 {
                            ps.display = Display::Inline;
                            ps.position = Position::Static;
                            ps.float = crate::style::Float::None;
                        }
                        styles.pseudo.insert((k, which), Rc::new(ps));
                    }
                    s
                };
                styles.of[k] = Some(st.clone());
                if let Some(f) = filter.as_mut() {
                    f.element(doc, k, true);
                }
                stack.push(Step::Exit(k));
                for &c in doc.children(k).iter().rev() {
                    stack.push(Step::Enter(c, st.clone()));
                }
            }
        }
        styles
    }

    /// The declarations that apply, lowest priority first.
    fn sorted_decls<'s>(
        &'s self,
        matched: &[(u32, u32, u16, u32, Option<PseudoElement>)],
        pe: Option<PseudoElement>,
        hints: &'s [PDecl],
        style_attr: Option<&'s [PDecl]>,
    ) -> Vec<&'s PDecl> {
        let mut all: Vec<((u8, u32, u32), &PDecl)> = Vec::new();
        for m in matched.iter().filter(|m| m.4 == pe) {
            let sh = &self.sheets[m.2 as usize];
            if !self.active[m.2 as usize][m.3 as usize] {
                continue;
            }
            for d in &sh.rules[m.3 as usize].decls {
                let level = match (sh.origin, d.important) {
                    (Origin::UserAgent, false) => UA_NORMAL,
                    (Origin::UserAgent, true) => UA_IMPORTANT,
                    (Origin::Author, false) => AUTHOR_NORMAL,
                    (Origin::Author, true) => AUTHOR_IMPORTANT,
                };
                all.push(((level, m.1, m.0), d));
            }
        }
        for d in hints {
            all.push(((HINTS, 0, 0), d));
        }
        for d in style_attr.unwrap_or(&[]) {
            all.push(((if d.important { STYLE_ATTR_IMPORTANT } else { STYLE_ATTR }, 0, 0), d));
        }
        // Stable sort keeps the declaration order inside one rule.
        all.sort_by_key(|x| x.0);
        all.into_iter().map(|x| x.1).collect()
    }
}

/// Computes a style from the winning declarations.
/// The intrinsic size keyword of a width value (see `ComputedStyle::width_kw`).
fn size_kw(v: &Sv) -> u8 {
    match v {
        Sv::Kw("min-content") => 1,
        Sv::Kw("max-content") => 2,
        Sv::Kw("fit-content") | Sv::FitLen(_) => 3,
        Sv::Kw("stretch" | "-webkit-fill-available") => 4,
        _ => 0,
    }
}

/// The property on the other horizontal side (left and right swapped).
fn swap_sides(p: Prop) -> Prop {
    use Prop::*;
    match p {
        MarginLeft => MarginRight,
        MarginRight => MarginLeft,
        PaddingLeft => PaddingRight,
        PaddingRight => PaddingLeft,
        BorderLeftWidth => BorderRightWidth,
        BorderRightWidth => BorderLeftWidth,
        BorderLeftStyle => BorderRightStyle,
        BorderRightStyle => BorderLeftStyle,
        BorderLeftColor => BorderRightColor,
        BorderRightColor => BorderLeftColor,
        Left => Right,
        Right => Left,
        p => p,
    }
}

fn compute(decls: &[&PDecl], parent: &ComputedStyle, initial: &ComputedStyle, root_font_size: f32, d: &Device) -> ComputedStyle {
    // The direction first: flow-relative inline declarations swap left and right in a right-to-left element.
    let rtl = match decls.iter().rev().find(|x| x.prop == Prop::Direction).map(|x| &x.value) {
        Some(Sv::Kw(k)) => *k == "rtl",
        Some(Sv::Wide(Wide::Initial)) => false,
        _ => parent.rtl,
    };
    let mut win: [Option<&Sv>; props::COUNT] = [None; props::COUNT];
    let mut flipped = [false; props::COUNT];
    for x in decls {
        let p = if x.flip && rtl { swap_sides(x.prop) } else { x.prop };
        win[p as usize] = Some(&x.value);
        flipped[p as usize] = x.flip && rtl;
    }
    let mut s = ComputedStyle::inherit_from(parent, initial);
    // Custom properties first: the other values may substitute them.
    let own: Vec<(Rc<str>, Rc<[crate::css::parser::Cv]>)> =
        decls.iter().filter_map(|x| if let Sv::Custom(n, v) = &x.value { Some((n.clone(), v.clone())) } else { None }).collect();
    if !own.is_empty() {
        s.custom = Rc::new(crate::css::vars::resolve(&parent.custom, &own));
    }
    // font-size first (em depends on it), then color (currentcolor depends on it), then the rest.
    // font-family before them: ex and ch depend on the font (font-size's own use them from the parent's).
    let (ex, ch) = LenCx::ratios(&parent.font_family);
    let mut cx = LenCx { font_size: parent.font_size, root_font_size, vw: d.width, vh: d.height, ex, ch, lh: parent.line_height_px() };
    // line-height after font-size: `lh` in the other properties is the element's own line height.
    let first = [Prop::FontFamily, Prop::FontSize, Prop::LineHeight, Prop::Color];
    let order = first.into_iter().chain(props::ALL.iter().copied().filter(|p| !first.contains(p)));
    for p in order {
        if p == Prop::Color {
            (cx.ex, cx.ch) = LenCx::ratios(&s.font_family);
        }
        if p == Prop::CustomProps {
            continue;
        }
        // Past line-height (set or inherited): `lh` is now this element's.
        if p == Prop::Color {
            cx.lh = s.line_height_px();
        }
        if p == Prop::FontSize && s.font_kw > 0.0 && !matches!(win[p as usize], Some(Sv::Len(_)) | Some(Sv::Kw(_))) {
            // An inherited keyword size (or initial `medium`) follows this element's family.
            s.font_size = s.font_kw * medium_of(&s.font_family);
            cx.font_size = s.font_size;
        }
        let Some(v) = win[p as usize] else { continue };
        // var(): substitute, then parse with the property's grammar; invalid means unset (the inherited or
        // initial value, which `s` already holds).
        let resolved;
        let v = if let Sv::Pending(name, raw) = v {
            let Some(toks) = crate::css::vars::substitute(raw, &s.custom) else { continue };
            let Some(list) = props::parse_declaration(name, &toks) else { continue };
            let want = if flipped[p as usize] { swap_sides(p) } else { p };
            let Some((_, val)) = list.into_iter().find(|(q, _)| *q == want) else { continue };
            resolved = val;
            &resolved
        } else {
            v
        };
        match v {
            Sv::Wide(w) => {
                let inherit = *w == Wide::Inherit || (*w == Wide::Unset && p.inherited());
                if inherit {
                    s.copy(p, parent);
                } else {
                    s.copy(p, initial);
                }
            }
            _ if p == Prop::FontSize => {
                s.font_size = font_size(v, parent.font_size, &cx);
                s.font_kw = match v {
                    Sv::Kw("larger") => parent.font_kw * 1.2,
                    Sv::Kw("smaller") => parent.font_kw / 1.2,
                    Sv::Kw(_) => s.font_size / MEDIUM,
                    _ => 0.0,
                };
                if s.font_kw > 0.0 {
                    s.font_size = s.font_kw * medium_of(&s.font_family);
                }
            }
            _ => s.apply(p, v, parent, &cx),
        }
        if p == Prop::FontSize {
            cx.font_size = s.font_size;
        }

    }
    s
}

/// CSS 2.1 §9.7 and the other fix-ups that make computed values consistent.
fn c_breadth(b: &Breadth, cx: &LenCx) -> CBreadth {
    match b {
        Breadth::Len(l) => CBreadth::Lp(len_lp(l, cx).unwrap_or(Lp::ZERO)),
        Breadth::Fr(f) => CBreadth::Fr(*f),
        Breadth::Auto => CBreadth::Auto,
        Breadth::MinContent => CBreadth::MinContent,
        Breadth::MaxContent => CBreadth::MaxContent,
    }
}

fn c_track(t: &TrackSize, cx: &LenCx) -> CTrack {
    match t {
        // A lone flexible size is minmax(auto, <flex>) (§7.2).
        TrackSize::One(Breadth::Fr(f)) => CTrack::MinMax(CBreadth::Auto, CBreadth::Fr(*f)),
        TrackSize::One(b) => {
            let b = c_breadth(b, cx);
            CTrack::MinMax(b, b)
        }
        TrackSize::MinMax(a, b) => CTrack::MinMax(c_breadth(a, cx), c_breadth(b, cx)),
        TrackSize::FitContent(l) => CTrack::FitContent(len_lp(l, cx).unwrap_or(Lp::ZERO)),
    }
}

fn c_item(i: &TrackItem, cx: &LenCx) -> CItem {
    match i {
        TrackItem::Names(n) => CItem::Names(n.clone()),
        TrackItem::Size(t) => CItem::Size(c_track(t, cx)),
        TrackItem::Repeat(c, body) => CItem::Repeat(*c, body.iter().map(|i| c_item(i, cx)).collect()),
        TrackItem::Subgrid => CItem::Subgrid,
    }
}

fn fixup(s: &mut ComputedStyle, is_root: bool, parent: &ComputedStyle) {
    for i in 0..4 {
        if matches!(s.border_style[i], BorderStyle::None | BorderStyle::Hidden) {
            s.border_width[i] = 0.0;
        }
    }
    if s.webkit_box && s.box_orient_vertical {
        // A vertical legacy box lays its children out one under the other, in a context of its own.
        s.display = match s.display {
            Display::Flex => Display::FlowRoot,
            Display::InlineFlex => Display::InlineBlock,
            d => d,
        };
    }
    if s.display != Display::None {
        if s.float != Float::None || is_root || matches!(s.position, Position::Absolute | Position::Fixed) {
            s.run_in = false;
        }
        if matches!(s.position, Position::Absolute | Position::Fixed) {
            s.float = Float::None;
            s.abs_inline = s.display.is_inline_level();
            s.display = s.display.blockified();
        } else if s.float != Float::None || is_root {
            s.display = s.display.blockified();
        }
        // The children of a flex or grid container are its items: blockified, and `float` does not apply to them
        // (CSS Flexbox 1 §4, CSS Grid 1 §6.1).
        if !is_root && matches!(parent.display, Display::Flex | Display::Grid | Display::InlineFlex | Display::InlineGrid) {
            s.float = Float::None;
            s.display = s.display.blockified();
            s.run_in = false;
        }
    }
    // Overflow: visible / clip pair with scroll / auto / hidden becomes auto / hidden (CSS Overflow 3 §3).
    let mixed = |a: Overflow, b: Overflow| matches!(a, Overflow::Visible | Overflow::Clip) && !matches!(b, Overflow::Visible | Overflow::Clip);
    if mixed(s.overflow_x, s.overflow_y) {
        s.overflow_x = if s.overflow_x == Overflow::Visible { Overflow::Auto } else { Overflow::Hidden };
    } else if mixed(s.overflow_y, s.overflow_x) {
        s.overflow_y = if s.overflow_y == Overflow::Visible { Overflow::Auto } else { Overflow::Hidden };
    }
    // Text decorations propagate to the in-flow descendants (not into floats, absolutes or atomic inlines).
    let blocks_propagation = s.is_out_of_flow() || matches!(s.display, Display::InlineBlock | Display::InlineTable);
    let (inh, inh_color) = if blocks_propagation { (0, s.color) } else { (parent.decorations_in_effect, parent.decorations_color) };
    s.decorations_in_effect = inh | s.decoration;
    s.decorations_color = if s.decoration != 0 { s.resolve(s.decoration_color) } else { inh_color };
}

// ---------------------------------------------------------------- presentational hints (HTML "Rendering")

fn hint(out: &mut Vec<PDecl>, css: &str) {
    out.extend(parse_style_attr(css));
}

/// A dimension attribute ("100", "50%") as CSS.
fn dim(v: &str) -> Option<String> {
    let v = v.trim();
    let digits: String = v.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    if digits.is_empty() {
        return None;
    }
    let pct = v[digits.len()..].trim_start().starts_with('%');
    Some(alloc::format!("{}{}", digits, if pct { "%" } else { "px" }))
}

/// A legacy color attribute value as CSS (named color or hex, with or without '#').
fn legacy_color(v: &str) -> Option<String> {
    let v = v.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("transparent") {
        return None;
    }
    if crate::css::color::parse_str(v).is_some() {
        return Some(v.into());
    }
    let h = v.trim_start_matches('#');
    if (h.len() == 3 || h.len() == 6) && h.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(alloc::format!("#{}", h));
    }
    None
}

pub fn presentational_hints(doc: &Document, id: NodeId) -> Vec<PDecl> {
    let mut out = Vec::new();
    let Some(e) = doc.element(id) else { return out };
    // An outermost <svg>: its width and height attributes are its CSS size (SVG 2 §8.2, geometry properties).
    if e.ns == Ns::Svg && e.name == "svg" && !doc.parent(id).and_then(|p| doc.element(p)).is_some_and(|p| p.ns == Ns::Svg) {
        for n in ["width", "height"] {
            if let Some(v) = e.attr(n).map(str::trim).filter(|v| !v.is_empty()) {
                let unitless = v.parse::<f32>().is_ok();
                hint(&mut out, &alloc::format!("{n}: {v}{}", if unitless { "px" } else { "" }));
            }
        }
    }
    // The SVG painting attributes are presentation attributes: style sheets override them (SVG 2 §6.6).
    if e.ns == Ns::Svg {
        if !matches!(e.name.as_str(), "animate" | "set" | "animateMotion" | "animateTransform") {
            for n in props::SVG_PROPS {
                if let Some(v) = e.attr(n).map(str::trim).filter(|v| !v.is_empty()) {
                    hint(&mut out, &alloc::format!("{n}: {v}"));
                }
            }
        }
        return out;
    }
    if e.ns != Ns::Html {
        return out;
    }
    let name = e.name.as_str();
    let a = |n: &str| e.attr(n);
    if let Some(c) = a("bgcolor").and_then(legacy_color)
        && matches!(name, "body" | "table" | "tr" | "td" | "th" | "thead" | "tbody" | "tfoot" | "marquee")
    {
        hint(&mut out, &alloc::format!("background-color: {}", c));
    }
    if let Some(b) = a("background")
        && matches!(name, "body" | "table" | "td" | "th")
    {
        hint(&mut out, &alloc::format!("background-image: url(\"{}\")", b.replace('"', "%22")));
    }
    if name == "body" {
        if let Some(c) = a("text").and_then(legacy_color) {
            hint(&mut out, &alloc::format!("color: {}", c));
        }
        for (attr, side) in [("marginheight", "top"), ("marginheight", "bottom"), ("marginwidth", "left"), ("marginwidth", "right"), ("topmargin", "top"), ("leftmargin", "left")] {
            if let Some(v) = a(attr).and_then(dim) {
                hint(&mut out, &alloc::format!("margin-{}: {}", side, v));
            }
        }
    }
    // (A canvas's width and height are its bitmap's size, its natural size: not hints.)
    if matches!(name, "table" | "td" | "th" | "img" | "iframe" | "video" | "embed" | "object" | "col" | "hr" | "input" | "applet" | "marquee") {
        if let Some(w) = a("width").and_then(dim) {
            hint(&mut out, &alloc::format!("width: {}", w));
        }
        if name != "hr"
            && let Some(h) = a("height").and_then(dim)
        {
            hint(&mut out, &alloc::format!("height: {}", h));
        }
    }
    if matches!(name, "tr") && let Some(h) = a("height").and_then(dim) {
        hint(&mut out, &alloc::format!("height: {}", h));
    }
    let align = a("align").map(|s| s.trim().to_ascii_lowercase());
    match (name, align.as_deref()) {
        ("table", Some("center")) => hint(&mut out, "margin-left: auto; margin-right: auto"),
        ("table", Some("left")) => hint(&mut out, "float: left"),
        ("table", Some("right")) => hint(&mut out, "float: right"),
        ("img" | "object" | "embed" | "iframe" | "video", Some(al @ ("left" | "right"))) => hint(&mut out, &alloc::format!("float: {}", al)),
        ("img" | "object" | "embed" | "iframe" | "video", Some("middle" | "absmiddle" | "center")) => hint(&mut out, "vertical-align: middle"),
        ("img" | "object" | "embed" | "iframe" | "video", Some(al @ ("top" | "bottom"))) => hint(&mut out, &alloc::format!("vertical-align: {}", al)),
        ("hr", Some("left")) => hint(&mut out, "margin-left: 0; margin-right: auto"),
        ("hr", Some("right")) => hint(&mut out, "margin-left: auto; margin-right: 0"),
        ("caption", Some(al @ ("top" | "bottom"))) => hint(&mut out, &alloc::format!("caption-side: {}", al)),
        (
            "div" | "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "td" | "th" | "tr" | "thead" | "tbody" | "tfoot" | "caption" | "legend",
            Some(al @ ("left" | "right" | "center" | "justify")),
        ) => hint(&mut out, &alloc::format!("text-align: {}", al)),
        (_, Some("middle")) if matches!(name, "div" | "td" | "th" | "tr") => hint(&mut out, "text-align: center"),
        _ => {}
    }
    if matches!(name, "td" | "th" | "tr" | "thead" | "tbody" | "tfoot" | "col")
        && let Some(v) = a("valign").map(|s| s.trim().to_ascii_lowercase())
        && matches!(v.as_str(), "top" | "middle" | "bottom" | "baseline")
    {
        hint(&mut out, &alloc::format!("vertical-align: {}", v));
    }
    if matches!(name, "td" | "th") && a("nowrap").is_some() {
        hint(&mut out, "white-space: nowrap");
    }
    if name == "table" {
        if let Some(b) = a("border") {
            let w = b.trim().parse::<u32>().unwrap_or(1);
            if w > 0 {
                hint(&mut out, &alloc::format!("border: {}px outset gray", w));
            }
        }
        if let Some(s) = a("cellspacing").and_then(dim) {
            hint(&mut out, &alloc::format!("border-spacing: {}", s));
        }
    }
    // Cells take the table's border="" and cellpadding="".
    if matches!(name, "td" | "th")
        && let Some(table) = ancestor_table(doc, id)
        && let Some(t) = doc.element(table)
    {
        if t.attr("border").is_some_and(|b| b.trim().parse::<u32>().unwrap_or(1) > 0) {
            hint(&mut out, "border: 1px inset gray");
        }
        if let Some(p) = t.attr("cellpadding").and_then(dim) {
            hint(&mut out, &alloc::format!("padding: {}", p));
        }
    }
    if name == "img" || name == "object" {
        if let Some(h) = a("hspace").and_then(dim) {
            hint(&mut out, &alloc::format!("margin-left: {0}; margin-right: {0}", h));
        }
        if let Some(v) = a("vspace").and_then(dim) {
            hint(&mut out, &alloc::format!("margin-top: {0}; margin-bottom: {0}", v));
        }
        if let Some(b) = a("border").and_then(dim) {
            hint(&mut out, &alloc::format!("border: {} solid", b));
        }
    }
    if name == "font" {
        if let Some(c) = a("color").and_then(legacy_color) {
            hint(&mut out, &alloc::format!("color: {}", c));
        }
        if let Some(f) = a("face") {
            hint(&mut out, &alloc::format!("font-family: {}", f));
        }
        if let Some(sz) = a("size") {
            let t = sz.trim();
            let base = if t.starts_with(['+', '-']) { 3 } else { 0 };
            let n: i32 = t.trim_start_matches('+').parse().unwrap_or(3);
            let k = (base + n).clamp(1, 7);
            let kw = ["x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large"][k as usize - 1];
            hint(&mut out, &alloc::format!("font-size: {}", kw));
        }
    }
    if name == "hr" {
        if let Some(c) = a("color").and_then(legacy_color) {
            hint(&mut out, &alloc::format!("border-color: {0}; background-color: {0}", c));
        }
        if a("noshade").is_some() {
            hint(&mut out, "border-style: solid; background-color: gray");
        }
        if let Some(sz) = a("size").and_then(|s| s.trim().parse::<u32>().ok()) {
            if sz <= 1 {
                hint(&mut out, "border-bottom-width: 0");
            } else {
                hint(&mut out, &alloc::format!("height: {}px", sz.saturating_sub(2)));
            }
        }
    }
    if matches!(name, "ul" | "ol" | "li") && let Some(t) = a("type") {
        // Handled by the UA sheet's [type] rules; nothing to add.
        let _ = t;
    }
    // (`<bdi>` without `dir` is `auto`.)
    if let Some(dir) = a("dir").map(|s| s.to_ascii_lowercase()).or_else(|| (name == "bdi").then(|| "auto".into())) {
        // `auto`: the direction of the first strong letter of the text (HTML §3.2.6.4), left to right without one.
        let dir = if dir == "auto" { if crate::bidi::first_strong(&doc.text_content(id)) == Some(true) { "rtl".into() } else { "ltr".into() } } else { dir };
        if dir == "rtl" || dir == "ltr" {
            hint(&mut out, &alloc::format!("direction: {}", dir));
        }
    }
    out
}

fn ancestor_table(doc: &Document, id: NodeId) -> Option<NodeId> {
    let mut cur = doc.parent(id);
    while let Some(p) = cur {
        if doc.is_html(p, &["table"]) {
            return Some(p);
        }
        cur = doc.parent(p);
    }
    None
}

/// Convenience: the default sheet + author sheets, styled for a device.
pub fn style_document(doc: &Document, author: &[Sheet], device: Device) -> Styles {
    let mut sheets = vec![ua_sheet()];
    sheets.extend_from_slice(author);
    Styler::new(doc, &sheets, device, Context::default()).run()
}

/// The text of every `<style>` element (in document order), for the caller to parse as author sheets.
pub fn style_elements(doc: &Document, device: &Device) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![Document::ROOT];
    while let Some(n) = stack.pop() {
        if doc.is_html(n, &["style"]) {
            let media_ok = doc.element(n).and_then(|e| e.attr("media")).is_none_or(|m| {
                crate::css::media::eval_str(m, device)
            });
            if media_ok {
                out.push(doc.text_content(n));
            }
            continue;
        }
        stack.extend(doc.children(n).iter().rev());
    }
    out
}

/// A background list value: the first layer's value and the others'.
fn layers(v: &Sv) -> (&Sv, &[Sv]) {
    match v {
        Sv::Layers(l) if !l.is_empty() => (&l[0], &l[1..]),
        _ => (v, &[]),
    }
}
