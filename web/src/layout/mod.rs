//! Layout (CSS 2.1 §8–§10, §17): the box tree built from the DOM and the computed styles (`build`), then the
//! block and inline formatting contexts with margin collapsing, floats, positioning, tables and list markers
//! (`block`, `inline`, `table`, `position`). The result is a tree of boxes with their rectangles and,
//! for block containers with inline content, the line boxes with their text runs — what painting needs.
//!
//! Coordinates: every box's rectangles are first relative to its formatting root's content box; `finish`
//! makes them absolute (page coordinates, the origin at the top-left of the initial containing block).

pub mod block;
pub mod build;
pub mod flex;
pub mod grid;
pub mod inline;
pub mod intrinsic;
pub mod position;
pub mod punct;
pub mod table;

use crate::dom::{Document, NodeId};
use crate::style::{ComputedStyle, Styles};
use alloc::{rc::Rc, string::String, vec::Vec};

pub type BoxId = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A block container (block, list-item, flow-root, flex and grid containers).
    Block,
    /// An anonymous block wrapping inline content next to blocks (CSS 2.1 §9.2.1.1).
    AnonBlock,
    /// A non-atomic inline element: its content lives in the parent container's inline items.
    InlineBox,
    /// An inline-level block container (inline-block): atomic in its line.
    InlineBlock,
    /// An image or another replaced element (also the form controls).
    Replaced,
    Table,
    TableRow,
    TableCell,
    TableCaption,
}

/// One item of an inline formatting context, in document order.
#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    /// An inline box starts / ends.
    Start(BoxId),
    End(BoxId),
    /// Text, styled by the box (the innermost inline box, or the container itself).
    Text(BoxId, String),
    /// An atomic inline (inline-block, image, inline table).
    Atomic(BoxId),
    /// A forced line break (`<br>`), styled by the box.
    Break(BoxId),
    /// Out-of-flow boxes met at this point of the flow.
    Float(BoxId),
    Abs(BoxId),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    pub fn h(&self) -> f32 {
        self.left + self.right
    }
    pub fn v(&self) -> f32 {
        self.top + self.bottom
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

/// A box's geometry: the content box plus the three edges around it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub content: Rect,
    pub padding: Edges,
    pub border: Edges,
    pub margin: Edges,
}

impl Frame {
    pub fn padding_box(&self) -> Rect {
        let c = self.content;
        Rect { x: c.x - self.padding.left, y: c.y - self.padding.top, w: c.w + self.padding.h(), h: c.h + self.padding.v() }
    }
    pub fn border_box(&self) -> Rect {
        let p = self.padding_box();
        Rect { x: p.x - self.border.left, y: p.y - self.border.top, w: p.w + self.border.h(), h: p.h + self.border.v() }
    }
    pub fn margin_box(&self) -> Rect {
        let b = self.border_box();
        Rect { x: b.x - self.margin.left, y: b.y - self.margin.top, w: b.w + self.margin.h(), h: b.h + self.margin.v() }
    }
    fn shift(&mut self, dx: f32, dy: f32) {
        self.content.x += dx;
        self.content.y += dy;
    }
}

/// A piece of a line box.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// Text (already collapsed and transformed) at x (left) with its baseline at `y`.
    Text { bx: BoxId, x: f32, y: f32, w: f32, text: String },
    /// An inline box's part on this line: its border box from x to x + w, top to top + h.
    Span { bx: BoxId, x: f32, w: f32, top: f32, h: f32, first: bool, last: bool },
    /// An atomic inline, already positioned through its frame.
    Atomic(BoxId),
}

/// A line box.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub rect: Rect,
    pub baseline: f32,
    pub pieces: Vec<Piece>,
}

/// A table column's style and its column group's.
pub type ColStyle = (Option<Rc<ComputedStyle>>, Option<Rc<ComputedStyle>>);

/// One side of a cell's collapsed border (CSS 2.1 §17.6.2): its width, style and color (of style `src`).
#[derive(Clone, Debug)]
pub struct CBorder {
    pub width: f32,
    pub style: crate::style::BorderStyle,
    pub color: crate::css::color::Color,
    pub src: Rc<ComputedStyle>,
}

#[derive(Clone, Debug)]
pub struct LBox {
    pub kind: Kind,
    pub node: Option<NodeId>,
    pub style: Rc<ComputedStyle>,
    /// Block-level children (blocks, including floats and absolutes among them), rows (table), cells (row).
    pub children: Vec<BoxId>,
    /// The inline content, when this block container has inline content.
    pub inlines: Vec<Inline>,
    /// Table captions.
    pub captions: Vec<BoxId>,
    /// A table's columns from `<col>` / `<colgroup>`: their widths (None: auto).
    pub cols: Vec<Option<crate::style::Lp>>,
    /// The styles of those columns: (the `<col>`, its `<colgroup>`).
    pub col_styles: Vec<ColStyle>,
    /// A cell's first column.
    pub col: u32,
    /// A table's caption heights above and below: its background and borders are only around the rows.
    pub captions_h: (f32, f32),
    /// A table row's row group: its background is drawn under the row (CSS 2.1 §17.5.1, layer 3).
    pub group: Option<Rc<ComputedStyle>>,
    /// A cell of a table with collapsed borders: its original style (the borders are resolved from it) and the
    /// resolved borders of its four sides (top, right, bottom, left), drawn centred on the grid lines.
    pub border_src: Option<Rc<ComputedStyle>>,
    pub collapsed: Option<Rc<[CBorder; 4]>>,
    /// Replaced elements: the intrinsic size, when known.
    pub intrinsic: Option<(f32, f32)>,
    /// The intrinsic size is a default one without a ratio (an `<iframe>`, an `<svg>` without one).
    pub no_ratio: bool,
    /// A ratio but no natural width or height (an `<svg>` with only a viewBox): an auto size fills the
    /// containing block's width (CSS 2.1 §10.3.2); `intrinsic` is then only its default size.
    pub fills: bool,
    /// An `<svg>` element in the page: the picture it draws.
    pub svg: Option<Rc<crate::svg::Svg>>,
    /// An image from generated content (`content: url(...)`): its address.
    pub url: Option<Rc<str>>,
    /// An outside list marker: its text and the box whose style draws it.
    pub marker: Option<(String, Rc<ComputedStyle>)>,
    pub colspan: u16,
    pub rowspan: u16,
    /// Results.
    pub frame: Frame,
    pub lines: Vec<Line>,
    /// The marker's position (left, baseline): relative to the content box during layout, absolute after.
    pub marker_at: Option<(f32, f32)>,
    /// True for formatting roots: their children's coordinates are relative to this box's content box.
    pub root: bool,
    /// Past a `line-clamp`: not shown.
    pub clamped: bool,
    /// The inline boxes cut by a block inside them whose parts here start after it (true) or end before it (false):
    /// those parts have no edges on that side (CSS 2.1 §9.2.1.1).
    pub cuts: Vec<(BoxId, bool)>,
    /// The baseline of the first / last line inside, relative to the content box top (for inline-block and table cells).
    pub first_baseline: Option<f32>,
    pub last_baseline: Option<f32>,
    /// The ::first-line style that applies to this box's first line, with the style of the element it belongs to
    /// (text whose color is that element's takes the first line's color).
    pub first_line: Option<(Rc<ComputedStyle>, Rc<ComputedStyle>)>,
}

impl LBox {
    pub fn new(kind: Kind, node: Option<NodeId>, style: Rc<ComputedStyle>) -> LBox {
        LBox {
            kind,
            node,
            style,
            children: Vec::new(),
            inlines: Vec::new(),
            captions: Vec::new(),
            cols: Vec::new(),
            col_styles: Vec::new(),
            col: 0,
            captions_h: (0.0, 0.0),
            group: None,
            border_src: None,
            collapsed: None,
            intrinsic: None,
            no_ratio: false,
            fills: false,
            svg: None,
            url: None,
            marker: None,
            colspan: 1,
            rowspan: 1,
            frame: Frame::default(),
            lines: Vec::new(),
            marker_at: None,
            first_line: None,
            root: false,
            clamped: false,
            cuts: Vec::new(),
            first_baseline: None,
            last_baseline: None,
        }
    }
}

/// Text measuring: the font engine (step 4) answers it; the tests use a fixed-width font.
pub trait Fonts {
    /// The advance width of `text` in the style's font (letter-spacing not included).
    fn width(&self, text: &str, style: &ComputedStyle) -> f32;
    /// (ascent, descent) of the style's font, in pixels, both positive.
    fn metrics(&self, style: &ComputedStyle) -> (f32, f32);
    /// `line-height: normal` for the style's font: its ascent + descent + line gap (CSS Inline 3 §5.1).
    fn normal_line_height(&self, style: &ComputedStyle) -> f32 {
        style.font_size * 1.2
    }
}

/// What layout asks about the page's resources.
pub trait Resources {
    /// The natural size of an image element, when it is loaded.
    fn image_size(&self, node: NodeId) -> Option<(f32, f32)>;
    /// The natural size of an image by its address (generated content), when it is loaded.
    fn url_size(&self, _url: &str) -> Option<(f32, f32)> {
        None
    }
}

pub struct NoResources;
impl Resources for NoResources {
    fn image_size(&self, _: NodeId) -> Option<(f32, f32)> {
        None
    }
}

/// A font where every character is `em * 0.5` wide, ascent 0.8 em, descent 0.2 em (for the tests).
pub struct MonoFonts;
impl Fonts for MonoFonts {
    fn width(&self, text: &str, style: &ComputedStyle) -> f32 {
        text.chars().count() as f32 * style.font_size * 0.5
    }
    fn metrics(&self, style: &ComputedStyle) -> (f32, f32) {
        (style.font_size * 0.8, style.font_size * 0.2)
    }
}

/// The laid-out page.
pub struct Layout {
    pub boxes: Vec<LBox>,
    /// The root box (the html element's), if anything is shown.
    pub root: Option<BoxId>,
    /// The initial containing block: the viewport size.
    pub viewport: (f32, f32),
    /// The page's total height and width (for scrolling).
    pub height: f32,
    pub width: f32,
    /// For every DOM node, the boxes it produced (an inline element split around blocks has several).
    pub of_node: Vec<Vec<BoxId>>,
    /// The document is in quirks mode.
    pub quirks: bool,
}

impl Layout {
    pub fn get(&self, b: BoxId) -> &LBox {
        &self.boxes[b]
    }
}

/// Lays out a styled document for a viewport `width` × `height`.
pub fn layout(doc: &Document, styles: &Styles, fonts: &dyn Fonts, res: &dyn Resources, width: f32, height: f32) -> Layout {
    let mut lay = build::build(doc, styles, fonts, res, (width, height));
    if let Some(root) = lay.root {
        let mut cx = block::Cx { fonts, boxes: &mut lay.boxes, viewport: (width, height), abs: Vec::new(), widths: alloc::collections::BTreeMap::new(), doc_root: Some(root), icb_h: None, grid_sub: Default::default(), clamping: false, clamp_n: None, given_h: None, grid_rows_hint: None, quirks: lay.quirks, stretch_open: (false, false) };
        block::layout_root(&mut cx, root, width, height);
        let abs = core::mem::take(&mut cx.abs);
        finish(&mut lay, root);
        position::layout_absolutes(&mut lay, fonts, abs);
        let r = lay.boxes[root].frame.margin_box();
        let (mut w, mut h) = (r.right(), r.bottom());
        for b in &lay.boxes {
            let bb = b.frame.border_box();
            if b.style.visible && bb.w > 0.0 {
                w = w.max(bb.right());
                h = h.max(bb.bottom());
            }
        }
        lay.height = h.max(height);
        lay.width = w.max(width);
    }
    lay
}

/// Turns the formatting-root-relative coordinates into page coordinates.
pub(crate) fn finish(lay: &mut Layout, root: BoxId) {
    // (box, dx, dy): add (dx, dy) to the box and its in-flow descendants.
    let mut stack = alloc::vec![(root, 0.0f32, 0.0f32)];
    while let Some((b, dx, dy)) = stack.pop() {
        let bx = &mut lay.boxes[b];
        bx.frame.shift(dx, dy);
        // A formatting root's own lines (like its descendants) are relative to its content box.
        let (ldx, ldy) = if bx.root { (bx.frame.content.x, bx.frame.content.y) } else { (dx, dy) };
        let (dx, dy) = (ldx, ldy);
        for l in &mut bx.lines {
            l.rect.x += dx;
            l.rect.y += dy;
            l.baseline += dy;
            for p in &mut l.pieces {
                match p {
                    Piece::Text { x, y, .. } => {
                        *x += dx;
                        *y += dy;
                    }
                    Piece::Span { x, top, .. } => {
                        *x += dx;
                        *top += dy;
                    }
                    Piece::Atomic(_) => {}
                }
            }
        }
        if let Some((mx, my)) = &mut bx.marker_at {
            // Stored relative to the content box until now.
            *mx += bx.frame.content.x;
            *my += bx.frame.content.y;
        }
        let (cdx, cdy) = if bx.root { (bx.frame.content.x, bx.frame.content.y) } else { (dx, dy) };
        let kids: Vec<BoxId> = bx.children.iter().chain(bx.captions.iter()).copied().collect();
        let atomics: Vec<BoxId> = bx.inlines.iter().filter_map(|i| if let Inline::Atomic(a) | Inline::Float(a) = i { Some(*a) } else { None }).collect();
        for k in kids.into_iter().chain(atomics) {
            stack.push((k, cdx, cdy));
        }
    }
}
