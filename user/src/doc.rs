//! P6-TUF-53 (coada #51): a simple document — paragraphs that are text, a title, a subtitle, or items of a bulleted
//! or numbered list, with bold letters — kept as a small subset of Markdown (`# `, `## `, `- `, `1. `, `**aldin**`,
//! `\` before a character that would otherwise be markup), and exported as plain text. Written for Cyber Universe;
//! the Markdown subset follows the CommonMark spec's ideas only. Included with `#[path]`; it only needs `alloc`.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text,
    Title,
    Subtitle,
    Bullet,
    Numbered,
}

impl Kind {
    /// The next kind for the "change paragraph" key: text, title, subtitle, bulleted, numbered, text...
    pub fn next(self) -> Kind {
        match self {
            Kind::Text => Kind::Title,
            Kind::Title => Kind::Subtitle,
            Kind::Subtitle => Kind::Bullet,
            Kind::Bullet => Kind::Numbered,
            Kind::Numbered => Kind::Text,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Title => "titlu",
            Kind::Subtitle => "subtitlu",
            Kind::Bullet => "lista",
            Kind::Numbered => "lista numerotata",
        }
    }

    pub fn is_list(self) -> bool {
        matches!(self, Kind::Bullet | Kind::Numbered)
    }
}

/// A paragraph: its kind, its letters and, for each letter, whether it is bold.
#[derive(Clone, Debug, PartialEq)]
pub struct Para {
    pub kind: Kind,
    pub text: Vec<char>,
    pub bold: Vec<bool>,
}

impl Para {
    pub fn new(kind: Kind) -> Para {
        Para { kind, text: Vec::new(), bold: Vec::new() }
    }

    pub fn plain(&self) -> String {
        self.text.iter().collect()
    }
}

/// The paragraphs of Markdown text: a line starting with `# `, `## `, `- ` / `* `, `1. ` is a title, subtitle or list
/// item; other lines next to each other form one text paragraph; empty lines separate them.
pub fn parse(md: &str) -> Vec<Para> {
    let mut out: Vec<Para> = Vec::new();
    let mut open_text = false;
    for raw in md.lines() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() {
            open_text = false;
            continue;
        }
        let t = line.trim_start();
        let (kind, rest) = if let Some(r) = t.strip_prefix("## ") {
            (Kind::Subtitle, r)
        } else if let Some(r) = t.strip_prefix("# ") {
            (Kind::Title, r)
        } else if let Some(r) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            (Kind::Bullet, r)
        } else if let Some(r) = numbered(t) {
            (Kind::Numbered, r)
        } else {
            (Kind::Text, t)
        };
        let (text, bold) = inline(rest);
        if kind == Kind::Text && open_text {
            let last = out.last_mut().expect("open text paragraph");
            last.text.push(' ');
            last.bold.push(false);
            last.text.extend(text);
            last.bold.extend(bold);
            continue;
        }
        open_text = kind == Kind::Text;
        out.push(Para { kind, text, bold });
    }
    out
}

/// The rest of a `12. ` line.
fn numbered(t: &str) -> Option<&str> {
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    (digits > 0 && digits < 10).then(|| t[digits..].strip_prefix(". ")).flatten()
}

/// Letters and their boldness from inline Markdown: `**` switches bold, `\x` is the letter x.
fn inline(s: &str) -> (Vec<char>, Vec<bool>) {
    let (mut text, mut bold) = (Vec::new(), Vec::new());
    let mut on = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek().is_some() => {
                text.push(chars.next().unwrap_or('\\'));
                bold.push(on);
            }
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                on = !on;
            }
            c => {
                text.push(c);
                bold.push(on);
            }
        }
    }
    (text, bold)
}

/// One paragraph's letters as inline Markdown.
fn inline_md(p: &Para, out: &mut String) {
    let mut on = false;
    for (i, &c) in p.text.iter().enumerate() {
        let b = p.bold.get(i).copied().unwrap_or(false);
        if b != on {
            out.push_str("**");
            on = b;
        }
        // Markup characters, and at the start of a text paragraph what would make it a title or a list item.
        let starts_markup = i == 0 && p.kind == Kind::Text && (c == '#' || c == '-' || c.is_ascii_digit());
        if c == '*' || c == '\\' || starts_markup {
            out.push('\\');
        }
        out.push(c);
    }
    if on {
        out.push_str("**");
    }
}

/// The document as Markdown: a blank line between paragraphs, none between items of the same list.
pub fn to_markdown(paras: &[Para]) -> String {
    let mut out = String::new();
    let mut number = 0;
    for (i, p) in paras.iter().enumerate() {
        if i > 0 {
            let same_list = p.kind.is_list() && paras[i - 1].kind == p.kind;
            out.push_str(if same_list { "\n" } else { "\n\n" });
        }
        number = if p.kind == Kind::Numbered { if i > 0 && paras[i - 1].kind == Kind::Numbered { number + 1 } else { 1 } } else { 0 };
        match p.kind {
            Kind::Title => out.push_str("# "),
            Kind::Subtitle => out.push_str("## "),
            Kind::Bullet => out.push_str("- "),
            Kind::Numbered => out.push_str(&format!("{}. ", number)),
            Kind::Text => {}
        }
        inline_md(p, &mut out);
    }
    if !paras.is_empty() {
        out.push('\n');
    }
    out
}

/// The document as plain text: titles underlined with `=`, subtitles with `-`, list items with "- " or "N. ".
pub fn to_text(paras: &[Para]) -> String {
    let mut out = String::new();
    for (i, p) in paras.iter().enumerate() {
        if i > 0 {
            let same_list = p.kind.is_list() && paras[i - 1].kind == p.kind;
            out.push_str(if same_list { "\n" } else { "\n\n" });
        }
        let text = p.plain();
        match p.kind {
            Kind::Title | Kind::Subtitle => {
                out.push_str(&text);
                out.push('\n');
                let mark = if p.kind == Kind::Title { "=" } else { "-" };
                out.push_str(&mark.repeat(text.chars().count().max(1)));
            }
            Kind::Bullet => {
                out.push_str("- ");
                out.push_str(&text);
            }
            Kind::Numbered => {
                out.push_str(&format!("{}. ", list_number(paras, i)));
                out.push_str(&text);
            }
            Kind::Text => out.push_str(&text),
        }
    }
    if !paras.is_empty() {
        out.push('\n');
    }
    out
}

/// The number of numbered item `i` (counted from the start of its list).
pub fn list_number(paras: &[Para], i: usize) -> usize {
    let mut n = 1;
    let mut j = i;
    while j > 0 && paras[j - 1].kind == Kind::Numbered {
        n += 1;
        j -= 1;
    }
    n
}
