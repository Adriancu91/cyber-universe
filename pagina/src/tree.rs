//! `Pagina`: the one meeting point between JavaScript and the browser's page.
//!
//! The bridge (`bridge.rs`) uses it, the page engine (`web/` in the OS repository) implements it; `arbore.rs` is
//! the small implementation used by our own tests. Nodes are plain numbers given by the implementation. The
//! bridge keeps all rules of the DOM Standard (validity checks, events, live collections): an implementation only
//! stores the tree, so every method here is a small, total operation. A node number that does not exist is
//! answered with `None` / an empty value, never with a panic.

use crate::cache::CacheMode;
use crate::cookies::From;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A node of the page, by the page engine's own number.
pub type Node = u32;

pub const HTML_NS: &str = "http://www.w3.org/1999/xhtml";
pub const SVG_NS: &str = "http://www.w3.org/2000/svg";
pub const MATHML_NS: &str = "http://www.w3.org/1998/Math/MathML";
pub const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
pub const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";
pub const XLINK_NS: &str = "http://www.w3.org/1999/xlink";

/// The answer of `Pagina::css_motion`.
#[derive(Clone, Debug, Default)]
pub struct Motion {
    /// Has any style changed since the last question?
    pub changed: bool,
    /// In tree order.
    pub list: Vec<Moved>,
}
/// An element whose style has changed, and that has, or had until now, a `transition-duration` or `transition-delay` above
/// zero or an `animation-name`. Only those that are shown (no element above has `display: none`; their own may be).
#[derive(Clone, Debug)]
pub struct Moved {
    pub el: Node,
    /// "" = the element itself, else `::before`, `::after`…
    pub pseudo: String,
    /// It was not shown before: there is no style to come from (but that of `@starting-style`).
    pub fresh: bool,
    /// The longhands whose computed values are not what they were (for a fresh one: not those of `@starting-style`).
    pub changed: Vec<String>,
}
/// Whose values: of now, of the last question before this one, now with the rules of `@starting-style`…
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moment {
    Now,
    Before,
    Starting,
    /// Of now, where `currentcolor` stays a word (for `computedStyleMap()`); the same answer as for `Now` will do.
    Said,
}

/// The numbers are the DOM Standard's `nodeType` values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum NodeKind {
    Element = 1,
    Text = 3,
    CData = 4,
    Pi = 7,
    Comment = 8,
    Document = 9,
    Doctype = 10,
    /// A DocumentFragment, a template's content or a shadow root.
    Fragment = 11,
}

/// One attribute, borrowed from the page. An empty `ns` / `prefix` means "null".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AttrRef<'a> {
    pub ns: &'a str,
    pub prefix: &'a str,
    pub local: &'a str,
    pub value: &'a str,
}

/// What a new node is made of.
#[derive(Clone, Copy, Debug)]
pub enum NewNode<'a> {
    Element { ns: &'a str, prefix: &'a str, local: &'a str },
    Text(&'a str),
    CData(&'a str),
    Comment(&'a str),
    Pi { target: &'a str, data: &'a str },
    Doctype { name: &'a str, public_id: &'a str, system_id: &'a str },
    Fragment,
}

/// Where the page's parser stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ParserStop {
    /// `</script>` of this element was read: the bridge runs it, then resumes the parser.
    Script(Node),
    /// All that has come so far is read; the document is not complete (`Pagina::open_part`, `Page::more`).
    More,
    End,
}

/// A voice that reads aloud (`Pagina::voices`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Voice {
    /// Its name for programs.
    pub uri: String,
    /// Its name for people.
    pub name: String,
    /// "ro-RO".
    pub lang: String,
}

/// What is to be read (`Pagina::say`). `rate` (0.1 … 10) and `pitch` (0 … 2): 1 = as usual; `volume`: 0 … 1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Saying<'a> {
    pub text: &'a str,
    pub lang: &'a str,
    /// The `uri` of the voice.
    pub voice: &'a str,
    pub rate: f64,
    pub pitch: f64,
    pub volume: f64,
}

/// An account in `AccountWindow::Choose`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Account<'a> {
    pub name: &'a str,
    /// The address, the phone or the user name.
    pub email: &'a str,
    /// Where its picture is (to be asked for without cookies), or nothing.
    pub picture: &'a str,
    /// Who keeps it.
    pub provider: &'a str,
    /// The pages of the site about private data and its terms, shown to who enters there for the first time; may be empty.
    pub privacy: &'a str,
    pub terms: &'a str,
}

/// What `Pagina::ask_account` has to show. `site` = who wants to know the user; `around` = the site of the whole page, when `site` is only
/// a frame in it (else empty): both are to be shown.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum AccountWindow<'a> {
    /// Nothing (any more).
    None,
    /// `context`: "signin", "signup", "use" or "continue".
    Choose { site: &'a str, around: &'a str, context: &'a str, accounts: Vec<Account<'a>> },
    /// He has to log in at the provider first.
    LogIn { site: &'a str, around: &'a str, provider: &'a str },
    /// He enters with the account of last time, without a question; "no" is still possible.
    Again { site: &'a str, around: &'a str, account: Account<'a> },
    /// The provider has refused: a word for programs (such as "access_denied") and a page that says more; both may be empty.
    Failed { site: &'a str, provider: &'a str, why: &'a str, more: &'a str },
}

/// What the user does in that window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AccountAnswer {
    /// He has closed it, or said no.
    No,
    /// This account of `Choose`.
    This(usize),
    /// He wants to log in; from `Choose`: with another account, at the provider of this one.
    LogIn(usize),
    /// He wants to read more about the error.
    More,
}

/// The answer to `Pagina::ask_passkey`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chosen {
    /// Which of the accounts shown (0 for a new key).
    pub which: usize,
    /// Has the user shown that it is him (his password or PIN, given now)? Sites count on it: only the truth.
    pub verified: bool,
}

/// `document.write` (`Pagina::parser_write`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Written<'a> {
    /// This text goes in at the insertion point: after what was written before, ahead of the rest of the page.
    Text(&'a str),
    /// The script that the writing stopped at has run: go on up to the insertion point.
    Go,
    /// That script has to wait for the running one to end: read nothing more until `parser_resume`.
    Block,
    /// Now that script begins to run: what it writes goes in right after it.
    Turn,
    /// (A document opened by `document.open`.) It has run: go on with all that was written.
    Rest,
}

/// A rectangle in CSS pixels, relative to the viewport.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Something loaded from an address.
#[derive(Clone, PartialEq, Debug)]
pub struct Resource {
    /// The final address, after redirects ("" = the one asked for).
    pub url: String,
    /// Media type without parameters, in lower case.
    pub content_type: String,
    pub body: String,
}

/// The page wants to go somewhere: a link, a form, `location`, `window.open`.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Navigation {
    pub url: String,
    /// "GET" or "POST".
    pub method: String,
    pub body: Option<Vec<u8>>,
    pub content_type: String,
    /// Takes the place of the current history entry.
    pub replace: bool,
    /// In a new tab.
    pub new_window: bool,
    /// Started by the user (a click, a key); a new tab without it is a popup.
    pub by_user: bool,
    /// The user wants to stay where he is: the new tab goes behind this one (Ctrl, or the middle button, on a link).
    pub behind: bool,
    /// `<a download>`: the suggested file name (maybe empty).
    pub download: Option<String>,
    /// The `Referer` header of the first request ("" = none).
    pub referrer: String,
    /// Whose cookies go with it (`Request::from`).
    pub from: From,
    /// More headers of that request: only for a file to keep (`download`), which the page engine brings by itself.
    pub headers: Vec<(String, String)>,
}

/// What the page engine tells about a `WebSocket` (`Page::socket`).
#[derive(Clone, PartialEq, Debug)]
pub enum SocketEvent {
    /// Connected; the protocol chosen by the server ("" = none).
    Open(String),
    Text(String),
    Bytes(Vec<u8>),
    /// `clean` = after a closing handshake. 1006 = the connection broke or was never made.
    Close { code: u16, reason: String, clean: bool },
}

/// History entries made inside the document (`pushState`, `#fragment`).
#[derive(Clone, PartialEq, Debug)]
pub enum HistoryChange {
    Push(String),
    Replace(String),
    /// Moved by this many entries, now at this address.
    Go(i32, String),
}

/// One HTTP exchange asked for by a script. The bridge applies the rules (same-origin, CORS, redirects): the page
/// engine sends exactly this and answers with whatever comes back, redirects included.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Request {
    /// Given back with the answer (`Page::response`).
    pub id: u32,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    /// Send the site's cookies, and keep the ones that come back.
    pub cookies: bool,
    /// Which cookies may go, after their `SameSite` (`cookies::Jar::get`; the same for `set` with those that come back).
    pub from: From,
    /// How the browser's memory of answers may be used (`cache::Cache`).
    pub cache: CacheMode,
    /// The sites for which an answer may be kept: what one page has brought does not show to the pages of another.
    pub partition: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Response {
    pub status: u16,
    pub status_text: String,
    /// After decompression; one entry per header line.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// A line of text, in pixels; its baseline begins at (0, 0), down is positive.
pub struct TextShape {
    pub width: f64,
    /// Of the font: how far it goes above and below the baseline.
    pub ascent: f64,
    pub descent: f64,
    /// The outlines of the letters, one after another: each step is its kind and its points: 0 = begin at (x, y), 1 = line to
    /// (x, y), 2 = curve through (cx, cy) to (x, y), 3 = curve through (cx, cy) and (dx, dy) to (x, y), 4 = close.
    pub outline: Vec<f32>,
}

/// The width that a line of text might have, when there are no fonts.
pub(crate) fn guess_text(font: &str, text: &str, letter: f64, word: f64) -> TextShape {
    let size: f64 = font.split_ascii_whitespace().find_map(|w| w.strip_suffix("px")?.parse().ok()).unwrap_or(10.0);
    // (The test font "Ahem" is a square.)
    let (wide, up, down) = if font.to_ascii_lowercase().contains("ahem") { (1.0, 0.8, 0.2) } else { (0.5, 0.9, 0.25) };
    let width = text.chars().map(|c| size * wide + letter + if c == ' ' { word } else { 0.0 }).sum();
    TextShape { width, ascent: size * up, descent: size * down, outline: Vec::new() }
}

/// Where the user is, as far as the system knows. What is not known is NaN.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Degrees (WGS 84).
    pub latitude: f64,
    pub longitude: f64,
    /// Metres.
    pub accuracy: f64,
    pub altitude: f64,
    pub altitude_accuracy: f64,
    /// Degrees from north, and metres a second.
    pub heading: f64,
    pub speed: f64,
    /// Milliseconds since 1970; NaN = now.
    pub time: f64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Whereabouts {
    At(Place),
    Unknown,
    #[default]
    Later,
}

/// A file that the user gives to the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GivenFile {
    pub name: String,
    /// Its way in the folder that was given, with the folder itself ("Poze/vara/mare.jpg"); "" = the file was given alone.
    pub path: String,
    /// "" = not known.
    pub content_type: String,
    /// Milliseconds since 1970.
    pub modified: f64,
    pub bytes: Vec<u8>,
}
/// What the user has selected (`Page::selected`). Both ends are the same = a caret.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selected {
    /// In a text field: both nodes are the field, the places are counted in its text. Else as for a `Range` of the DOM.
    pub field: bool,
    /// (node, place: UTF-16 units of a text, or children of an element)
    pub start: (Node, u32),
    pub end: (Node, u32),
    /// It was made from its end to its start: the caret is at `start`.
    pub backward: bool,
    /// One can write here: the caret is to be seen.
    pub editable: bool,
}
/// What `Pagina::open_picker` is asked to show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picker<'a> {
    /// The user's files. `accept` = what the page would like (".pdf,image/*", "" = anything): for the filter of the list, the
    /// user may still choose something else. `camera` = "user" or "environment" when a new picture is wanted ("" = not).
    Files { many: bool, folder: bool, accept: &'a str, camera: &'a str },
    /// The lines of a `<select>` (its marks say which are chosen). Its size in the page is that of one line.
    List { many: bool },
    /// "date", "month", "week", "time" or "datetime-local".
    Moment(&'a str),
    Color,
}
/// What a script asks with its own words, while it waits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Question<'a> {
    Alert,
    Confirm,
    /// With the text that is already written in the field.
    Prompt(&'a str),
}

/// A named piece of text with a colour of its own: ranges as (node, offset, node, offset).
#[derive(Clone, Debug, PartialEq)]
pub struct TextHighlight {
    pub name: String,
    /// "highlight", "spelling-error", "grammar-error".
    pub kind: String,
    pub priority: i32,
    pub ranges: Vec<(Node, u32, Node, u32)>,
}

pub trait Pagina {
    // ---- reading the tree
    /// The document shown in this page.
    fn document(&self) -> Node;
    fn kind(&self, n: Node) -> Option<NodeKind>;
    fn parent(&self, n: Node) -> Option<Node>;
    fn first_child(&self, n: Node) -> Option<Node>;
    fn last_child(&self, n: Node) -> Option<Node>;
    fn next_sibling(&self, n: Node) -> Option<Node>;
    fn prev_sibling(&self, n: Node) -> Option<Node>;
    /// The node document (a document answers itself).
    fn owner_document(&self, n: Node) -> Node;
    /// An "HTML document", as opposed to an XML one.
    fn is_html_document(&self, doc: Node) -> bool;
    /// The document's "quirks mode".
    fn is_quirks(&self, _doc: Node) -> bool {
        false
    }
    /// Set by the parser for pages without a proper doctype.
    fn set_quirks(&mut self, _doc: Node, _quirks: bool) {}
    /// Elements only; "" = no namespace.
    fn namespace(&self, n: Node) -> &str;
    /// Elements only; "" = no prefix.
    fn prefix(&self, n: Node) -> &str;
    /// Local name of an element, target of a processing instruction, name of a doctype.
    fn local_name(&self, n: Node) -> &str;
    /// Text of a Text, CDATA, Comment or processing instruction node.
    fn data(&self, n: Node) -> &str;
    /// (public id, system id) of a doctype.
    fn doctype_ids(&self, n: Node) -> (&str, &str);
    fn attr_count(&self, el: Node) -> usize;
    /// Attributes in document order.
    fn attr_at(&self, el: Node, i: usize) -> Option<AttrRef<'_>>;

    // ---- changing the tree (the bridge has already checked that the change is allowed)
    fn new_document(&mut self, html: bool) -> Node;
    fn new_node(&mut self, doc: Node, what: NewNode<'_>) -> Node;
    /// `child` has no parent; `before` is a child of `parent` or `None` (= at the end).
    fn insert(&mut self, parent: Node, child: Node, before: Option<Node>);
    fn remove(&mut self, child: Node);
    /// Changes the node document of `n` alone (the bridge walks the subtree).
    fn set_owner_document(&mut self, n: Node, doc: Node);
    fn set_data(&mut self, n: Node, data: &str);
    /// Changes the value of the attribute (`ns`, `local`), or adds it at the end.
    fn set_attr(&mut self, el: Node, ns: &str, prefix: &str, local: &str, value: &str);
    fn remove_attr(&mut self, el: Node, ns: &str, local: &str);
    /// What the pseudo-classes need to know about a custom element, as words: "defined", "enabled", "disabled",
    /// "valid", "invalid", "popover-open", "modal" and "fullscreen" (any element), "state:x" (`:state(x)`, percent-encoded). An element with a `-` in its name and without
    /// "defined" is not `:defined` yet: many sites hide it until then.
    fn set_marks(&mut self, _el: Node, _words: &str) {}
    fn marks(&self, _el: Node) -> &str {
        ""
    }
    /// What a field holds now, when a script or the user has changed it: from here on this is shown, not what the
    /// attributes say (`None` = the attributes again). `checked` is for check boxes, radio buttons and options.
    fn set_field(&mut self, _el: Node, _value: Option<&str>, _checked: Option<bool>, _indeterminate: bool) {}
    /// The last `value` of `set_field` (for `:dir()` of a field with `dir=auto`).
    fn field_text(&self, _el: Node) -> Option<&str> {
        None
    }
    /// The last `checked` of `set_field`.
    fn field_checked(&self, _el: Node) -> Option<bool> {
        None
    }
    /// The element that gets the keys now (`None` = the page itself).
    fn focused(&mut self, _el: Option<Node>) {}
    /// What `:hover`, `:active`, `:focus`, `:focus-visible` and `:focus-within` mean from now on (the bridge follows the mouse
    /// and the keys): to give to the selectors of the style sheets, if this is not known otherwise.
    fn pointed(&mut self, _state: &alloc::rc::Rc<crate::selectors::Focused>) {}
    /// The content fragment of an HTML `template` element.
    fn template_content(&mut self, _el: Node) -> Option<Node> {
        None
    }
    /// The element whose shadow tree begins at `root`: the language and the direction of the text come from there.
    fn host_of(&self, _root: Node) -> Option<Node> {
        None
    }
    /// Makes a shadow root for `el` (a Fragment that layout shows in place of the element's children).
    fn attach_shadow(&mut self, _el: Node) -> Option<Node> {
        None
    }
    /// The bridge will never use this detached subtree (or document) again, with the contents of its templates and its
    /// shadow trees, which come one by one: the memory may be taken back and the numbers given to new nodes.
    fn forget(&mut self, _n: Node) {}

    // ---- parsing
    /// The HTML fragment parsing algorithm: `context` is the element the text is meant for; the result is a new
    /// Fragment owned by `context`'s document.
    fn parse_fragment(&mut self, context: Node, html: &str) -> Node;
    /// Parses a whole text into the empty document `doc`; scripts are not run. An error = not well-formed XML.
    fn parse_document(&mut self, doc: Node, text: &str) -> Result<(), String>;
    /// Starts reading `text` into the empty document `doc` of a frame; `parser_resume` does the work.
    fn open_document(&mut self, _doc: Node, _text: &str) {}
    /// The same when only the beginning of the text is here: the rest comes with `parser_feed`, and the parser answers
    /// `ParserStop::More` when it has nothing to read meanwhile. `false` = not supported: the text is then gathered and
    /// given to `open_document` when it is complete.
    fn open_part(&mut self, _doc: Node, _text: &str) -> bool {
        false
    }
    /// The next piece of the text of a document opened with `open_part`; `last` = there is no other.
    fn parser_feed(&mut self, _doc: Node, _text: &str, _last: bool) {}
    /// What the parser of `doc` has here and has not read yet: while it waits for a script, the bridge looks for files that it
    /// can ask for early. `None` = not supported.
    fn parser_rest(&self, _doc: Node) -> Option<String> {
        None
    }
    /// Goes on reading document `doc` (the page or a frame) until a script has to run.
    fn parser_resume(&mut self, _doc: Node) -> ParserStop {
        ParserStop::End
    }

    /// Fields that the parser has put outside of the form they belong to, since the last time: (field, form). Old sites write a
    /// form among the rows of a table; without this its fields are not sent. With our parser: `html::Parser::fields`.
    fn parser_fields(&mut self) -> Vec<(Node, Node)> {
        Vec::new()
    }

    /// Scripts that the parser has made since the last time from a tag with an attribute written twice: their nonce is
    /// not believed (CSP, "is element nonceable"), since such a tag may have swallowed the attributes of another one.
    /// With our parser: `html::Parser::doubled`.
    fn parser_doubled(&mut self) -> Vec<Node> {
        Vec::new()
    }

    /// `document.write` while the parser of `doc` is stopped at a script, or after `open_document(doc, "")`: reads what is
    /// written, as far as it makes whole pieces (half a tag waits for the rest), and stops at a script like
    /// `parser_resume`. `None` = not supported: the text is then read on its own, as a separate piece of HTML.
    fn parser_write(&mut self, _doc: Node, _what: Written<'_>) -> Option<ParserStop> {
        None
    }

    /// From now on the parser of `doc` also stops (`ParserStop::Script`) at the custom elements with this name (`<name>`, or `is="name"`):
    /// once when the element is made, not in the tree yet, and once when it has come into the tree, before what is inside it. With our
    /// parser: `html::Parser::watch`; it is told again to every new parser of the document. Without this, elements become custom ones after
    /// what is around them has been read.
    fn parser_watch(&mut self, _doc: Node, _name: &str) {}
    /// The parser of `doc` has stopped at `el`, which is not in the tree yet: `instead` takes its place. With our parser:
    /// `html::Parser::made`.
    fn parser_made(&mut self, _doc: Node, _el: Node, _instead: Node) {}

    /// The line of the page (from 1) on which the text of an inline script begins, for the errors it shows. Asked while
    /// the parser is stopped at it.
    fn script_line(&self, _script: Node) -> u32 {
        1
    }

    /// The column of that line (from 1) at which the text of the script begins, for what the page's policy (CSP) reports.
    fn script_column(&self, _script: Node) -> u32 {
        1
    }

    /// Nodes the parser has put into documents since the last call, in order. Without them, scripts do not see the
    /// parser's changes (MutationObserver), frames and custom elements.
    fn parser_inserted(&mut self) -> Vec<Node>;

    // ---- layout (0 / None without layout)
    /// Width and height of the viewport, in CSS pixels.
    fn viewport(&self) -> (f64, f64) {
        (800.0, 600.0)
    }
    /// The boxes of an element, after a layout if one is needed.
    fn rects(&mut self, _el: Node) -> Vec<Rect> {
        Vec::new()
    }
    /// A script changed the sheet of a `<style>` / `<link>`, or the sheets adopted by a document or a shadow root
    /// (`owner`): this is its whole text now.
    fn set_style_sheet(&mut self, _owner: Node, _css: &str) {}
    /// The policy of the page (CSP) does not let the sheet of this `<style>` count, or the `style` attribute of any other
    /// element (`true`); or lets it again (`false`).
    fn forbid_style(&mut self, _el: Node, _forbidden: bool) {}
    /// Text of the sheet loaded for a `<link rel=stylesheet>`.
    fn style_sheet(&mut self, _link: Node) -> Option<String> {
        None
    }
    /// An `<img>` (maybe not in the page) got the address `url` ("" = only `srcset`). The answer comes through
    /// `Page::resource_loaded`, like for the images and sheets found by the parser.
    fn load_image(&mut self, _el: Node, _url: &str) {}
    /// The boxes of a pseudo-element of an element (`::before`, `::after`, `::marker`, `::backdrop`, `::scroll-button(left)` …),
    /// like `rects`, in the window of its document. Empty = it makes no box (or the page engine does not say).
    fn pseudo_rects(&mut self, _el: Node, _pseudo: &str) -> Vec<Rect> {
        Vec::new()
    }
    /// Elements at a point of the viewport, the topmost first.
    fn hit_test(&mut self, _x: f64, _y: f64) -> Vec<Node> {
        Vec::new()
    }
    /// The same in one document (of a frame), at a point counted from the corner of its own window; only its elements.
    fn hit_test_in(&mut self, _doc: Node, x: f64, y: f64) -> Vec<Node> {
        self.hit_test(x, y)
    }
    /// The places of the letters `from..to` (UTF-16 units) of a text, a rectangle for each line; with `from` = `to`, where a
    /// caret would stand there, 0 wide.
    fn text_rects(&mut self, _text: Node, _from: usize, _to: usize) -> Vec<Rect> {
        Vec::new()
    }
    /// Width and height of everything that can be scrolled to in an element, from its padding edge ("scrolling area"); for a
    /// document, of its whole page. `None` = no layout.
    fn scroll_size(&mut self, _n: Node) -> Option<(f64, f64)> {
        None
    }
    /// From now on this `<iframe>` (or `<frame>`, `<object>`, `<embed>`) shows this document.
    fn frame_shows(&mut self, _frame: Node, _doc: Node) {}
    /// Computed value of a CSS property, as text.
    fn computed_style(&mut self, _el: Node, _property: &str) -> Option<String> {
        None
    }
    /// A view transition (CSS View Transitions 1 and 2) of `scope` (the root element, for one of the whole page) has made its
    /// pseudo-elements: in `names` one line for each name, `name<TAB>classes<TAB>old<TAB>new` (the classes split by spaces;
    /// old / new = "1" when there is that picture), and in `css` its "dynamic view transition style sheet". `names` = "-": it
    /// has begun, nothing is captured yet (from now on `scope` has the name "root" if the page gives it none); "": it is over. The page engine draws them and answers `pseudo_style` for them with the sheet of the
    /// standard (user-agent origin) under the page's own rules; it also lets their animations move (`css_motion`).
    fn set_view_transition(&mut self, _scope: Node, _names: &str, _css: &str) {}
    /// The same for a pseudo-element (`pseudo` = `::before`, `::after`, `::marker`…); `None` = it has none.
    fn pseudo_style(&mut self, _el: Node, _pseudo: &str, _property: &str) -> Option<String> {
        None
    }
    /// The style that the animations of scripts (`element.animate()`) give an element in this moment, as in a `style`
    /// attribute (`opacity: 0.4; transform: translate(3px, 0px)`); "" = none any more. It is stronger than all the sheets
    /// and the attribute, but not than `!important`. `computed_style` answers without it.
    fn set_animated_style(&mut self, _el: Node, _style: &str) {}
    /// Does the value of `property` for `el` (`pseudo` = "" for the element itself, else `::before` …) come from a
    /// declaration with `!important` (of the page, of the user or of the browser's own sheet)? Then animations do not
    /// change it, though transitions still do (CSS Cascade 5, 6.1); the bridge leaves it out of what it gives through
    /// `set_animated_style`. `false` = as before: animations are over everything.
    fn important(&mut self, _el: Node, _pseudo: &str, _property: &str) -> bool {
        false
    }
    /// `CSS.registerProperty` in the document `doc` (CSS Properties and Values API 1, 4): from now on the custom property `name`
    /// is of the kind `syntax` ("*" = any; the bridge has checked it and `initial`), inherits or not, and starts with `initial`
    /// (`None` = the guaranteed-invalid value). It wins over the `@property` rules of the sheets, which the page engine reads
    /// itself, with the same meaning (the last valid one, of the document or of a shadow tree in it, counts).
    fn register_property(&mut self, _doc: Node, _name: &str, _syntax: &str, _inherits: bool, _initial: Option<&str>) {}
    /// How the custom property `name` is registered in the document of `el`, by a script or by `@property`: (syntax, inherits,
    /// initial value). `None` = it is not.
    fn registration(&mut self, _el: Node, _name: &str) -> Option<(String, bool, Option<String>)> {
        None
    }
    /// What the animations written in SVG (`<animate>`, `<animateTransform>`, `<animateMotion>`) make of an attribute in this
    /// moment (`width` = "12.5", `transform` = "matrix(…) rotate(3)"): the element is drawn with it, though `attr` goes on
    /// giving the old one; `None` = none any more. Properties of CSS come through `set_animated_style`.
    fn set_animated_attribute(&mut self, _el: Node, _name: &str, _value: Option<&str>) {}
    /// What CSS may set in motion (`transition`, `animation`) since the last question about this document; the question
    /// itself is the "style change event" of CSS Transitions. Asked before each frame and whenever a script looks at a
    /// style or at a size, so "nothing has changed" must be a quick answer. Who answers leaves transitions and animations
    /// to the bridge: it tells the events and gives the values of each moment through `set_animated_style` and
    /// `set_animated_pseudo`. `None` = the page engine runs them itself, and tells with `Page::css_motion`.
    fn css_motion(&mut self, _doc: Node) -> Option<Motion> {
        None
    }
    /// The computed value (a `width` of `auto` is "auto", without what `set_animated_style` gave) of a property at that
    /// moment; `pseudo` = "" for the element itself.
    fn motion_style(&mut self, _el: Node, _pseudo: &str, _property: &str, _when: Moment) -> Option<String> {
        None
    }
    /// `set_animated_style` for `::before` and the like.
    fn set_animated_pseudo(&mut self, _el: Node, _pseudo: &str, _style: &str) {}
    /// The elements of `doc` shown over all the others, the last one on top: open popovers and modal dialogs (those whose
    /// `marks` have "modal" also get a `::backdrop`, and what is behind them gets no clicks).
    fn set_top_layer(&mut self, _doc: Node, _els: &[Node]) {}
    /// Can a page have the whole screen (`requestFullscreen`)? `false` = scripts are told that it cannot be had.
    fn can_fullscreen(&self) -> bool {
        false
    }
    /// This element of the page that is shown now has the whole screen, without the browser's bars: it stands over everything, as
    /// large as the screen (its `marks` have "fullscreen", for `:fullscreen`; what is behind it is not seen). `None` = back
    /// to the window. After the size has changed: `Page::resized`. The browser has to say how to get out: the Escape key
    /// does it, or (`escape` = `false`: the page wants that key for itself) holding it down.
    fn set_fullscreen(&mut self, _el: Option<Node>, _escape: bool) {}
    /// A game catches the mouse (`true`): the pointer is hidden and stays where it is, and its movements come through
    /// `Page::mouse_by`; clicks and the wheel come as always, and what scrolls is the element that has it. `raw` = without the
    /// acceleration of the system. The answer says if it can be done (`false` when it is let go does not matter).
    fn catch_mouse(&mut self, _on: bool, _raw: bool) -> bool {
        false
    }
    /// What the user (or the system) prefers, for `matchMedia`: `prefers-color-scheme` → `dark`, `prefers-reduced-motion` → `reduce`,
    /// `prefers-contrast`, `pointer`, `hover`… (the words are those of Media Queries). `None` = the usual answer. When something
    /// changes: `Page::resized`. The same for your own sheets: `medii::matches`.
    fn media_word(&self, _feature: &str) -> Option<String> {
        None
    }
    /// What the user has said about a permission ("geolocation", "notifications", "camera" …) for a site: 0 = no, 1 = he is to be
    /// asked, 2 = yes. When it changes: `Page::permissions_changed`.
    fn permission(&self, _origin: &str, _name: &str) -> u8 {
        0
    }
    /// May sites have service workers (`navigator.serviceWorker`)? Their registrations are kept with `set_database`. Say yes only if
    /// the pages opened by the user are asked from them too (`Page::has_service`, `Page::open_through`).
    fn service_workers(&self) -> bool {
        false
    }
    /// A notice for the user (`new Notification`), from a site that he has allowed: (origin, title, text, address of the picture,
    /// tag: a new notice with the same tag takes the place of the old one). `false` = it cannot be shown.
    fn notify(&mut self, _origin: &str, _title: &str, _body: &str, _icon: &str, _tag: &str) -> bool {
        false
    }
    /// A site takes back a notice that it has shown.
    fn take_notice(&mut self, _origin: &str, _title: &str, _tag: &str) {}
    /// A page asks for a permission for which `permission` says "he is to be asked" (1): ask the user. `true` = he is being asked, his
    /// answer comes with `Page::permissions_changed` (if he will not say, answer 0 for this visit); `false` = nobody asks here.
    fn ask_permission(&mut self, _origin: &str, _name: &str) -> bool {
        false
    }
    /// A number on the icon of a site; 0 = none, `None` = only a sign that there is something.
    fn set_badge(&mut self, _origin: &str, _n: Option<u64>) {}
    /// A tab of this page (0 = the page itself) comes in front: the user has pressed a notice of it.
    fn bring_forward(&mut self, _tab: u32) {}
    /// The user does not want his data sold or shared (`navigator.globalPrivacyControl`; the requests then say it too, `Sec-GPC: 1`).
    fn keep_private(&self) -> bool {
        false
    }
    /// Is there a small window in which a film goes on above everything (Picture-in-Picture)?
    fn has_small_window(&self) -> bool {
        false
    }
    /// Shows this film there (its size is given), in place of the one before; `None` = closes it. Says how large the window is. The
    /// user closes it, or makes it larger: `Page::small_window`.
    fn small_window(&mut self, _el: Option<Node>, _width: f64, _height: f64) -> Option<(f64, f64)> {
        None
    }
    /// Do the frames and files of other sites get their cookies? With `false` a frame has to ask (`document.requestStorageAccess`, the
    /// permission "storage-access"): the requests that get none say `From::Nobody`.
    fn third_party_cookies(&self) -> bool {
        true
    }
    /// Can the user enter sites with an account he has elsewhere ("Continue with Google") through your own window? With `false` pages do not
    /// see any of it, and use the windows of the provider. What it keeps (who is logged in where, which account was given to which page)
    /// comes to `set_storage` under the name "fedcm:".
    fn accounts(&self) -> bool {
        false
    }
    /// Shows that window, another one, or none; the answer comes through `Page::account_answer`.
    fn ask_account(&mut self, _what: AccountWindow<'_>) {}
    /// Can the user enter sites with access keys ("passkeys") kept by you? With `false` pages do not see any of it, and use passwords.
    /// Say `true` only when the four functions after this one are in place.
    fn passkeys(&self) -> bool {
        false
    }
    /// All the access keys that you keep, as you got them in `keep_passkey`.
    fn kept_passkeys(&mut self) -> Vec<String> {
        Vec::new()
    }
    /// Keep this access key (a new one, or instead of the one with the same `id`); `None` = forget it. The text has the private key in
    /// it: whoever reads it can enter the user's account, so keep it encrypted, and show it to nobody.
    fn keep_passkey(&mut self, _id: &str, _key: Option<&str>) {}
    /// A site (its name is given) wants a new access key for an account (`make`), or one of those that the user has for it: show the site and
    /// the accounts (name, name to show), let the user choose, and come back; the page waits. Never say yes for him. `None` = he does not want.
    /// No accounts and not `make` = he has no key for this site: tell him, and come back when he has closed it (the site must not learn it by the time).
    fn ask_passkey(&mut self, _make: bool, _site: &str, _names: &[(&str, &str)]) -> Option<Chosen> {
        None
    }
    /// A site asks for a name and a password that you keep for it: (name, password, the name to show). `ask` = let the user choose and say yes;
    /// without it, only if he has said before that he needs not be asked. `None` = nothing (always right).
    fn password(&mut self, _origin: &str, _ask: bool) -> Option<(String, String, String)> {
        None
    }
    /// A site offers a name and a password to be kept, after the user has come in: ask him first.
    fn keep_password(&mut self, _origin: &str, _id: &str, _password: &str, _name: &str) {}
    /// The user has gone out of a site: from now on it gets a password only after he is asked.
    fn ask_before_password(&mut self, _origin: &str) {}
    /// Where the user is (`navigator.geolocation`; asked only when he has allowed the site). `precise` = with the best
    /// means. `Later` = not known yet: call `Page::place_changed` when it is, and whenever it changes.
    fn place(&mut self, _precise: bool) -> Whereabouts {
        Whereabouts::Unknown
    }
    /// The screen has to stay lit (`true`), or may go dark again.
    fn keep_awake(&mut self, _on: bool) {}
    /// The page gives something to another program (`navigator.share`): title, text, address, how many files. `false` = the
    /// user has given it up, or there is nobody to give it to.
    fn share(&mut self, _title: &str, _text: &str, _url: &str, _files: u32) -> bool {
        false
    }
    /// A site wants to open all the links of a kind (`navigator.registerProtocolHandler`: `mailto:` for a mail site): `scheme`, the
    /// address of its page, with `%s` where the link goes, and who asks. Ask the user, and keep it for later; `true` = from now on
    /// the pages here do so. `on` = `false`: it wants them no more.
    fn handles(&mut self, _on: bool, _scheme: &str, _url: &str, _origin: &str) -> bool {
        false
    }
    /// Does the screen feel fingers? Asked once, for each page. With `true` sites use what they have made for phones (and some leave the
    /// mouse aside), so say it only where there is such a screen.
    fn has_touch(&self) -> bool {
        false
    }
    /// How many points of the screen make one `px`, with what the user has enlarged: 1, 1.25, 2 … (`devicePixelRatio`; pages take larger
    /// pictures by it). When it changes: `Page::resized`.
    fn pixel_ratio(&self) -> f64 {
        1.0
    }
    /// The page wants something that the user chooses from a list of yours (he has pressed the field, or a script did it for him
    /// after a press). Show it and go on; what came of it: `Page::chose_files`, `chose_options`, `chose_value`. `false` = there is
    /// no such list here.
    fn open_picker(&mut self, _el: Node, _what: Picker<'_>) -> bool {
        false
    }
    /// The voices that can read a text aloud, the usual one first. None = pages hear that it cannot be done.
    fn voices(&self) -> Vec<Voice> {
        Vec::new()
    }
    /// A page asks for a text to be read aloud (the user has pressed something in it before). One at a time; how it goes:
    /// `Page::said(id, …)`. `false` = it cannot be done.
    fn say(&mut self, _id: u32, _what: &Saying<'_>) -> bool {
        false
    }
    /// What is being read: "cancel" (stop; no `said` any more), "pause", "resume".
    fn hush(&mut self, _what: &str) {}
    /// Tab (or, `back`, Shift+Tab) has passed the last thing of the page. `true` = the focus goes to what the browser has around the
    /// page, as the line of addresses (its way back: `Page::focus_comes`); `false` = it goes on from the other end of the page.
    fn focus_leaves(&mut self, _back: bool) -> bool {
        false
    }
    /// The mouse is over a text field, at this place of the window: before which letter of its text (UTF-16 units) does the caret go?
    /// `None` = measured by the bridge, from `rects` and `text_shape`: good for one line; lines broken by you only you know.
    fn field_hit(&mut self, _el: Node, _x: f64, _y: f64) -> Option<usize> {
        None
    }
    /// `alert`, `confirm`, `prompt`: show the question above the page, say which site asks (`origin`), and come back with the answer;
    /// the script waits until then (do not call `Page` meanwhile). `None` = "Cancel", or the window was closed; for the
    /// others any text means "OK". A page that asks again and again: offer to stop it, and answer `None`.
    fn ask_user(&mut self, what: Question<'_>, _origin: &str, text: &str) -> Option<String> {
        if what == Question::Alert {
            self.log(&format!("[alert] {text}"));
        }
        None
    }
    /// A script asks for the page on paper (`window.print()`): this document (of the page or of a frame), laid out with the styles for
    /// `print`. The script waits until you come back.
    fn print(&mut self, _doc: Node) {}
    /// The pieces of text of a document that are coloured by name (`CSS.highlights`, styled by `::highlight(name)`), all of
    /// them, each time something has changed; those with a higher priority (then the later ones) lie above.
    fn set_highlights(&mut self, _doc: Node, _all: &[TextHighlight]) {}
    /// What the clipboard of the system holds: (MIME type, bytes), the best form first. `None` = the host has none of its own
    /// (the pages of this engine then share one between them). Types: `text/plain` (UTF-8), `text/html`, `image/png`,
    /// `image/svg+xml`, `web …` (kept between pages only).
    fn clipboard(&self) -> Option<Vec<(String, Vec<u8>)>> {
        None
    }
    /// The user copied, or a page that may wrote something.
    fn set_clipboard(&mut self, _parts: Vec<(String, Vec<u8>)>) {}
    /// Scroll position of an element (`None` = the page; the document of a frame = that frame's page).
    fn scroll(&self, _el: Option<Node>) -> (f64, f64) {
        (0.0, 0.0)
    }
    /// The page engine keeps it between the ends of what can be scrolled.
    fn set_scroll(&mut self, _el: Option<Node>, _x: f64, _y: f64) {}
    /// A relative scroll (`scrollBy`, the wheel, a finger, the keys) has just moved `el`: the sign of the move on each axis
    /// (0 = not on that one; the axis then keeps its last way). For `scroll-state(scrolled: …)` (CSS Conditional 5, 7.5).
    fn scrolled_toward(&mut self, _el: Option<Node>, _x: i8, _y: i8) {}
    /// Does a container query (the prelude of an `@container` rule, without the name of the rule) hold for `el` now?
    /// For `Element.matchContainer` (CSSWG proposal, PR 13551). `None` = not known (model: `Arbore::container_matches`,
    /// with `containere::read`, `containere::When::holds` and the host's `containere::Ask`).
    fn container_matches(&mut self, _el: Node, _query: &str) -> Option<bool> {
        None
    }
    /// A value with its container units (`cqw` …, CSS Conditional 5, 7.6) worked out in px for `el` (also the letters of
    /// the root and the lines); `angles` = angles in `deg` too. For the values that animations reach. `None` = not known
    /// (model: `Arbore::in_px`, with `Styles::in_px`).
    fn in_px(&mut self, _el: Node, _value: &str, _angles: bool) -> Option<String> {
        None
    }
    /// Something a script changed has to be drawn.
    fn redraw(&mut self) {}

    // ---- the world outside
    /// Address of the page.
    fn url(&self) -> String {
        "about:blank".into()
    }
    /// Milliseconds since the Unix epoch.
    fn now_ms(&mut self) -> f64 {
        0.0
    }
    /// Used for `crypto.getRandomValues` too: it has to come from a source fit for secrets.
    fn random_u64(&mut self) -> u64 {
        0x9E37_79B9_7F4A_7C15
    }
    fn time_zone(&mut self) -> Option<String> {
        None
    }
    /// One line of `console.log` and of uncaught errors.
    fn log(&mut self, _text: &str) {}
    /// Starts an exchange; its answer comes later, through `Page::response`.
    fn request(&mut self, _r: Request) {}
    /// The script does not want the answer any more.
    fn cancel_request(&mut self, _id: u32) {}
    /// The same for a synchronous `XMLHttpRequest`: waits for the answer. `None` = it failed.
    fn request_now(&mut self, _r: Request) -> Option<Response> {
        None
    }
    /// `document.cookie` of a document at `url` (without the HttpOnly ones).
    fn cookies(&mut self, _url: &str) -> String {
        String::new()
    }
    fn set_cookie(&mut self, _url: &str, _text: &str) {}
    /// The same two, for a document that may be inside a page of another site (`from`).
    fn cookies_from(&mut self, url: &str, _from: From) -> String {
        self.cookies(url)
    }
    fn set_cookie_from(&mut self, url: &str, text: &str, _from: From) {
        self.set_cookie(url, text)
    }
    /// `document.referrer` of the page.
    fn referrer(&self) -> String {
        String::new()
    }
    /// The headers with which the page came: its policies (`Referrer-Policy`, `sandbox` …) count from its first script.
    fn page_headers(&self) -> Vec<(String, String)> {
        Vec::new()
    }
    /// When the way to this page began (a click, an address), in the time of `now_ms`: `performance` counts from there.
    /// `None` = now.
    fn navigation_began(&self) -> Option<f64> {
        None
    }
    /// The encoding in which the page came, by its name in the "Encoding" standard (`encoding::find` says it from the first
    /// bytes): its forms and the queries of its links are written in it.
    fn encoding(&self) -> String {
        "UTF-8".into()
    }
    /// `true` = scripts, modules, frames, workers, images and style sheets come through `request` too, with the bridge's
    /// rules for all of them (redirects, CORS, `SameSite` cookies, referrer, types); `load` and `load_later` are then not
    /// used for `http`, images are shown with `show_image` (not `load_image`) and sheets with `set_style_sheet`.
    fn requests_all(&self) -> bool {
        false
    }
    /// The bytes of an image for this element have come: its size, or `None` when it cannot be shown.
    fn show_image(&mut self, _el: Node, _url: &str, _content_type: &str, _bytes: &[u8]) -> Option<(f64, f64)> {
        None
    }
    /// The image of this element has so many pixels for one of the page (a file for sharp screens, from `srcset`): without
    /// a size of its own it is shown that many times smaller. Comes just before `show_image`, always.
    fn image_density(&mut self, _el: Node, _density: f64) {}
    /// The pixels of the picture that this element shows (its first one, if it moves): width, height, then red, green, blue,
    /// alpha for each pixel, the colours not multiplied. For `drawImage` and `createPattern` of `<canvas>`.
    fn picture_of(&mut self, _el: Node) -> Option<(u32, u32, Vec<u8>)> {
        None
    }
    /// The same for the bytes of a file (`createImageBitmap`).
    fn decode_picture(&mut self, _content_type: &str, _bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
        None
    }
    /// Does the page engine bring the fonts of the sheets (`@font-face`) by itself? `false` = the bridge brings them all and
    /// gives them with `add_font`.
    fn loads_fonts(&self) -> bool {
        true
    }
    /// Samples to be heard, made by a script (Web Audio): its context, how many a second, and for each channel (left, right)
    /// numbers between -1 and 1. They come about 50 ms before they are to be heard, piece after piece.
    fn play_sound(&mut self, _context: u32, _rate: f64, _channels: &[Vec<f32>]) {}
    /// The context is gone: forget what it has not played yet.
    fn stop_sound(&mut self, _context: u32) {}
    /// How many samples a second the sound card takes.
    fn sound_rate(&self) -> f64 {
        48000.0
    }
    /// May pages be heard before the user has clicked or pressed a key?
    fn may_sound(&self) -> bool {
        true
    }
    /// The sound in a file (MP3, AAC, Opus …); WAV, FLAC and Ogg Vorbis are read without asking (`cyber_media`). `None` = not known.
    fn decode_sound(&mut self, _file: &[u8]) -> Option<crate::sunet::Sound> {
        None
    }
    /// "canPlayType" of films and sounds: 0 = no, 1 = maybe, 2 = probably ([`crate::media::known`] knows the usual types). A page
    /// engine that plays nothing leaves it at 0: pages then offer something else (or what we play ourselves, `open_media`).
    fn can_play(&self, _mime: &str) -> u8 {
        0
    }
    /// The file of an `<audio>` or `<video>` has come: can it be played? ([`crate::media::read`] reads its length and its size.)
    /// `None` = not by the page engine: WebM with VP8 and the sounds `cyber_media` reads are then played by us (`Page::films_changed`,
    /// `Page::film_picture` give the picture; the sound comes through `play_sound`).
    fn open_media(&mut self, _el: Node, _url: &str, _file: &[u8]) -> Option<crate::media::Media> {
        None
    }
    /// A film or a sound was started, stopped, moved, made louder … `None` = its file is not used any more. Between two calls it
    /// goes on by itself: at `at + rate · (seconds since the call)`.
    fn media_state(&mut self, _el: Node, _now: Option<&crate::media::Playing>) {}
    /// A film brought in pieces by a script (Media Source Extensions): the bytes of the piece, and how many seconds later than
    /// they say its frames are. The numbers of the readers of one film (picture, sound) come with `media_feeds`.
    fn feed_media(&mut self, _feed: u32, _piece: &[u8], _offset: f64) {}
    /// The frames between these moments are gone.
    fn unfeed_media(&mut self, _feed: u32, _from: f64, _to: f64) {}
    /// The element plays what comes through these readers.
    fn media_feeds(&mut self, _el: Node, _feeds: &[u32]) {}
    /// A script has brought a font (`new FontFace(…)`, `document.fonts.load(…)`): its number, its family in small letters, its
    /// descriptors as in `@font-face` (`font-style: normal; font-weight: bold …`), its file (TTF, OTF, WOFF, WOFF2).
    /// `false` = the file is no font. It counts until `drop_font`.
    fn add_font(&mut self, _number: u32, _family: &str, _descriptors: &str, bytes: &[u8]) -> bool {
        matches!(bytes.get(..4), Some([0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf" | b"wOFF" | b"wOF2")) && bytes.len() > 100
    }
    fn drop_font(&mut self, _number: u32) {}
    /// The same for a font of the computer (`local("Arial")`), by its full name; `false` = there is none.
    fn local_font(&mut self, _number: u32, _name: &str, _family: &str) -> bool {
        false
    }
    /// May pages list the fonts of the computer (Local Font Access, `queryLocalFonts`), after the person allows it
    /// ("local-fonts", through `permission` and `ask_permission`)? `false` = the function is not there.
    fn has_local_fonts(&self) -> bool {
        false
    }
    /// The fonts of the computer, in any order ([`crate::fonturi::names`] reads them from a font file).
    fn local_fonts(&mut self) -> Vec<crate::fonturi::LocalFont> {
        Vec::new()
    }
    /// The whole file of one of them, by its PostScript name (for a collection: the whole collection).
    fn local_font_file(&mut self, _postscript: &str) -> Option<Vec<u8>> {
        None
    }
    /// Can the person take a colour from anywhere on the screen (EyeDropper API)? `false` = the API is not there.
    fn has_eyedropper(&self) -> bool {
        false
    }
    /// A page opens the eyedropper (number `id`; one at a time). Until it is closed, the person's clicks and keys do not reach
    /// the page. The colour chosen, or that the person gave up (Esc), comes with `Page::colour_picked`. `false` = it cannot
    /// be opened now.
    fn open_eyedropper(&mut self, _id: u32) -> bool {
        false
    }
    /// The page does not want it any more (its `AbortSignal`, or it is gone): close it without a colour.
    fn close_eyedropper(&mut self, _id: u32) {}
    /// A line of text for `<canvas>`, in the CSS font `font` (`italic bold 20px Arial, sans-serif`), with so much more room
    /// after each letter and each space. Without fonts: only a guess of its width.
    fn text_shape(&mut self, font: &str, text: &str, letter: f64, word: f64) -> TextShape {
        guess_text(font, text, letter, word)
    }
    /// Leaves the page (or opens a tab). The page goes on until its place is taken.
    fn navigate(&mut self, _n: Navigation) {}
    /// A script opened a window that it can go on talking to (`window.open`, a link with `target`): a new tab, number
    /// `tab`, in which this same `Page` shows a document of its own (`tab_shows`). `false` = not supported, or not
    /// wanted (a popup that the user did not ask for, see `by_user`): the address then comes through `navigate`, with
    /// `new_window`, and the two pages cannot reach each other.
    fn open_tab(&mut self, _tab: u32, _by_user: bool) -> bool {
        false
    }
    /// The tab shows this document from now on; it is read and drawn like the page's own.
    fn tab_shows(&mut self, _tab: u32, _doc: Node) {}
    /// A script has closed the tab. (When the user does it: `Page::tab_closed`.)
    fn close_tab(&mut self, _tab: u32) {}
    /// The address bar and the list of visited places have to follow.
    fn history_changed(&mut self, _c: HistoryChange) {}
    /// `history.go()` past the entries of this document.
    fn history_go(&mut self, _delta: i32) {}
    /// Entries of other documents in this tab's history.
    fn history_others(&self) -> u32 {
        0
    }
    /// What a site (`origin`) has kept: `localStorage` (`local`) or this tab's `sessionStorage`. Here and at the databases `origin` is only a
    /// name to keep things under: for a frame in a page of another site it is "https://its.site^https://site.of.the.page".
    fn storage(&mut self, _local: bool, _origin: &str) -> Vec<(String, String)> {
        Vec::new()
    }
    /// One change: `value` `None` = the key is removed, `key` `None` = everything is.
    fn set_storage(&mut self, _local: bool, _origin: &str, _key: Option<&str>, _value: Option<&str>) {}
    /// The site of `url` wants nothing to be left of it here (`Clear-Site-Data`, when the user leaves his account): its cookies
    /// (`cookies::Jar::clear_site`), the answers remembered for it (`cache::Cache::clear_site`; the text = `Request::partition`).
    /// What it has kept itself (storage, databases, files) is removed through the functions below.
    fn clear_site(&mut self, _url: &str, _cookies: bool, _cache: Option<&str>) {}
    /// Does the person have files here that pages may open when they choose them (File System Access)? `false` = the
    /// pickers (`showOpenFilePicker` …) are not there, and pages keep what they open in the browser.
    fn has_disk(&self) -> bool {
        false
    }
    /// The system's Open / Save / Folder window. `kind`: 0 open (one or, with `multiple`, more files), 1 save (the file is
    /// made, empty, if it is not there), 2 a folder. `accept`: "description|mime .ext .ext,mime .ext;…" (may be empty);
    /// `suggested`: the name offered for saving; `start`: where to begin — a path, `:documents` (`:desktop`, `:downloads`,
    /// `:music`, `:pictures`, `:videos`) or empty. The answer: the chosen paths, cut at '/'; `None` = the person gave up.
    fn pick_files(&mut self, _kind: u8, _multiple: bool, _accept: &str, _suggested: &str, _start: &str) -> Option<Vec<String>> {
        None
    }
    /// What is at a path: 0 nothing, 1 a file, 2 a folder.
    fn disk_kind(&mut self, _path: &str) -> u8 {
        0
    }
    /// The names in a folder and whether each is a folder.
    fn disk_list(&mut self, _path: &str) -> Option<Vec<(String, bool)>> {
        None
    }
    /// A file's bytes and when it last changed (ms since 1970).
    fn disk_read(&mut self, _path: &str) -> Option<(Vec<u8>, f64)> {
        None
    }
    /// The file now holds these bytes (it is there already).
    fn disk_write(&mut self, _path: &str, _bytes: &[u8]) -> bool {
        false
    }
    /// Makes an empty file or folder (its folder is there).
    fn disk_make(&mut self, _path: &str, _folder: bool) -> bool {
        false
    }
    /// Removes a file or a folder (with what is in it only if `recursive`).
    fn disk_remove(&mut self, _path: &str, _recursive: bool) -> bool {
        false
    }
    /// Moves or renames (nothing is at `to`).
    fn disk_rename(&mut self, _from: &str, _to: &str) -> bool {
        false
    }
    /// The page asks to read (or with `write`, also to change) what is at a path, after the person did something; the host
    /// asks the person. `true` = allowed.
    fn disk_allow(&mut self, _path: &str, _write: bool) -> bool {
        false
    }
    /// What a site has kept with `indexedDB`: the entries whose name begins with `prefix`, in any order. `None` =
    /// this page engine keeps nothing (databases then last as long as the page).
    fn database(&mut self, _origin: &str, _prefix: &str) -> Option<Vec<(String, Vec<u8>)>> {
        None
    }
    /// One entry changed (`None` = removed). Called when a transaction ends well, for all its changes one after the other.
    fn set_database(&mut self, _origin: &str, _name: &str, _value: Option<&[u8]>) {}
    /// Removes all entries whose name begins with `prefix`.
    fn drop_database(&mut self, _origin: &str, _prefix: &str) {}
    /// Opens a WebSocket connection (`protocols`: "a, b" or ""); what happens comes back through `Page::socket`.
    fn socket_open(&mut self, _id: u32, _url: &str, _protocols: &str, _origin: &str) {}
    /// The same, with whose cookies may go in the handshake.
    fn socket_open_from(&mut self, id: u32, url: &str, protocols: &str, origin: &str, _from: From) {
        self.socket_open(id, url, protocols, origin)
    }
    fn socket_send(&mut self, _id: u32, _data: &[u8], _binary: bool) {}
    /// 1005 = without a code.
    fn socket_close(&mut self, _id: u32, _code: u16, _reason: &str) {}
    /// The same as `load`, without making the page wait: the answer comes later, through `Page::loaded`. `false` = not
    /// supported, `load` is then used for everything.
    fn load_later(&mut self, _id: u32, _url: &str) -> bool {
        false
    }
    /// An external script or the page of a frame, by absolute address, redirects followed.
    fn load(&mut self, _url: &str) -> Option<Resource> {
        None
    }
}

/// Next node after `n` in tree order, without leaving the subtree of `root`.
pub fn next_in_tree<P: Pagina + ?Sized>(p: &P, n: Node, root: Node) -> Option<Node> {
    p.first_child(n).or_else(|| next_skipping(p, n, root))
}

/// Next node in tree order after the whole subtree of `n`.
pub fn next_skipping<P: Pagina + ?Sized>(p: &P, mut n: Node, root: Node) -> Option<Node> {
    loop {
        if n == root {
            return None;
        }
        if let Some(s) = p.next_sibling(n) {
            return Some(s);
        }
        n = p.parent(n)?;
    }
}

/// Value of the attribute without namespace named `local`.
pub fn attr<'a, P: Pagina + ?Sized>(p: &'a P, el: Node, local: &str) -> Option<&'a str> {
    (0..p.attr_count(el)).filter_map(|i| p.attr_at(el, i)).find(|a| a.ns.is_empty() && a.local == local).map(|a| a.value)
}

pub fn is_ascii_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c')
}
