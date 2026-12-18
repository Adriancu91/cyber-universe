//! The e-mail window (P6-TUF-98, row 10 of the TUF lab queue, plan step 5.6), on top of `mail.rs` and the account of
//! `email.rs`. Three views, one at a time over the whole window:
//!   the list    the newest messages (Up / Down, Enter or a click opens one; Ctrl+N write, Ctrl+L reload, Esc close);
//!               P6-TUF-99: Ctrl+F search the folder (type, Enter; Esc back to the whole list), Ctrl+D the folders
//!               P6-TUF-110: Ctrl+T all -> only unread -> only starred (the server searches; Esc back to all)
//!               P6-TUF-111: Space chooses messages (Ctrl+A all); Del, Ctrl+M, Ctrl+U, Ctrl+I then act on all chosen
//!   the folders the folders of the account with their kind (Enter or a click opens one; Esc back)
//!   a message   headers, the text wrapped to the window, the attachments (1-9 or a click opens one; Up / Down / Space scroll; Ctrl+R answer,
//!               Ctrl+S save the attachments in <stick or disk>/primite, Ctrl+E save the message in
//!               <stick or disk>/email/scrisoare-N.eml; Esc back)
//!   writing     To, Subject, Attachments (paths, separated by commas), the text (Tab moves between them;
//!               Ctrl+T send; Esc twice gives up and keeps the draft in <stick or disk>/email/ciorne);
//!               P6-TUF-106: while To is typed, the matching people of the address book drop down under it
//!               (Up / Down choose, Tab or Enter take one, Esc hides them)
//!               P6-TUF-112: in Attachments the files of a folder drop down under it (<stick or disk> at first, then
//!               the folder of the last file taken): Down / Up choose, Enter or Tab take a file (", " after it, for
//!               the next one) or open a folder, ".." goes up, typing narrows the list, Esc hides it
//!   the drafts  P6-TUF-107: Ctrl+O in the list: the drafts kept by Esc, newest first; Enter writes one again. Once it is
//!               sent (or kept again), its old file goes to ciorne/trimise (ciorne/vechi): out of the list, not deleted
//! `email <file.eml>` opens a saved message straight away, without an account (Files opens `.eml` files this way).
//! Nothing is ever written over an existing file. The mailbox is only read (EXAMINE, BODY.PEEK), as in the terminal,
//! except when a message is moved (P6-TUF-102: to the trash or another folder; nothing is deleted for good) and for
//! the mark "read" (P6-TUF-103: opening a message sets it, Ctrl+U changes it).
//! Inspiration (ideas only): the three screens of phone mail apps (list, message, compose). No code from them.

use super::{Config, Many, account_names, act_on_many, book_matches, book_shown, read_book, carried, config_named, cut, filter_text, forward_subject, forward_text, raw_header, reply_all, reply_one, folder_kind, folders, imap_session, mail, move_message, is_password, read_attachments, read_file, read_message, search, seen_now, send_message, set_flagged, set_seen, signature, signature_block, short_date, size_text, unread_text, write_new};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DELETE, KEY_DOWN, KEY_END, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{error_text, println};

const W: usize = 960;
const H: usize = 640;
/// The bar with the title and the buttons.
const TOP: usize = 40;
const BAR_Y: usize = H - 26;
const LINE_H: usize = 22;
const CHAR_W: usize = 12;
const COLS: usize = (W - 24) / CHAR_W;
const ROW_H: usize = 48;
/// The search line over the list, when there is one.
const SEARCH_H: usize = 32;
/// The rows of the folder list.
const FOLDER_H: usize = 2 * LINE_H;
const FOLDER_ROWS: usize = (BAR_Y - TOP) / FOLDER_H;
const TEXT_ROWS: usize = (BAR_Y - TOP - 8) / LINE_H;
/// How many of the newest messages are listed.
const SHOWN: u32 = 50;
/// P6-544: how far apart (in pixels, each way) the two halves of a double click may be.
const SAME_SPOT: usize = 8;
/// The writing view: the three one-line fields, then the text.
const FIELD_H: usize = 30;
const LABEL_W: usize = 150;
const ED_Y: usize = TOP + 10 + 3 * FIELD_H + 10;
const ED_ROWS: usize = (BAR_Y - ED_Y - 4) / LINE_H;

const BG: u32 = 0x00_FA_FB_FD;
const HEAD_BG: u32 = 0x00_1F_3A_5F;
const HEAD_TEXT: u32 = 0x00_FF_FF_FF;
const BUTTON: u32 = 0x00_2E_6F_B0;
const TEXT: u32 = 0x00_20_20_20;
const SOFT: u32 = 0x00_60_6C_78;
/// P6-TUF-109: the star of an important message.
const STAR: u32 = 0x00_E8_A8_00;
/// The star's rows around its centre: (dy, half width).
const STAR_ROWS: [(i32, i32); 11] = [(-5, 0), (-4, 0), (-3, 1), (-2, 1), (-1, 5), (0, 4), (1, 3), (2, 3), (3, 4), (4, 5), (5, 5)];

/// A small five-pointed star centred on (cx, cy), about 11 pixels across; the two lowest rows split into the two legs.
fn star(c: &mut Canvas, cx: usize, cy: usize) {
    for (dy, half) in STAR_ROWS {
        let y = (cy as i32 + dy) as usize;
        if dy >= 4 {
            let gap = dy - 2;
            c.fill((cx as i32 - half) as usize, y, (half - gap + 1) as usize, 1, STAR);
            c.fill((cx as i32 + gap) as usize, y, (half - gap + 1) as usize, 1, STAR);
        } else {
            c.fill((cx as i32 - half) as usize, y, (2 * half + 1) as usize, 1, STAR);
        }
    }
}
/// P6-TUF-115: a paperclip, about 7 x 13 pixels around (cx, cy), for a message with attachments (the font has none).
fn clip(c: &mut Canvas, cx: usize, cy: usize) {
    let (x, y) = (cx - 3, cy - 6);
    c.fill(x, y + 3, 1, 8, SOFT); // the outer loop: left side, bottom, right side, top
    c.fill(x + 1, y + 11, 5, 1, SOFT);
    c.fill(x + 6, y + 1, 1, 10, SOFT);
    c.fill(x + 2, y, 4, 1, SOFT);
    c.fill(x + 2, y + 1, 1, 8, SOFT); // the inner wire, joined to the top
    c.fill(x + 4, y + 3, 1, 7, SOFT);
    c.fill(x + 3, y + 9, 1, 1, SOFT);
}
const SEL: u32 = 0x00_D6_E6_F7;
const LINE: u32 = 0x00_DD_E2_E8;
const QUOTE: u32 = 0x00_3A_7D_44;
const FIELD_BG: u32 = 0x00_FF_FF_FF;
const FOCUS: u32 = 0x00_2E_6F_B0;
const CURSOR: u32 = 0x00_C0_30_30;
const BAR: u32 = 0x00_E2_E7_EC;
const ERROR: u32 = 0x00_B0_20_20;
/// P6-TUF-111: a message chosen with Space (the row and the bar on its left).
const CHOSEN: u32 = 0x00_DD_F0_DD;
const CHOSEN_BAR: u32 = 0x00_2E_8B_3E;

static mut PIXELS: [u32; W * H] = [0; W * H];

#[derive(Clone, Copy, PartialEq)]
enum View {
    List,
    Folders,
    Drafts,
    Read,
    Write,
}

/// What is being written.
struct Draft {
    /// To, Subject, Attachments.
    fields: [Vec<char>; 3],
    lines: Vec<Vec<char>>,
    /// 0..=2 the fields, 3 the text.
    focus: usize,
    row: usize,
    col: usize,
    top: usize,
    in_reply_to: String,
    /// P6-TUF-104: the attachments of a forwarded message, sent along with the files of the field.
    carried: Vec<(String, Vec<u8>)>,
    esc_once: bool,
    /// P6-TUF-106: the chosen row of the address book's list under "Catre", and whether Esc hid the list.
    pick: usize,
    hidden: bool,
    /// P6-TUF-107: the draft file this was opened from (it leaves the list once the letter goes or is kept again).
    file: Option<String>,
    /// P6-532: how a new letter or an opened draft looked at first; left so, Esc keeps nothing and moves nothing.
    start: Option<([Vec<char>; 3], Vec<Vec<char>>)>,
    /// P6-532: the attachments of a forwarded letter that this draft lost when it was kept (their names; "" = none).
    lost: String,
    /// P6-531: an arrow was used in that list since the last letter typed.
    moved: bool,
}

impl Draft {
    fn new() -> Draft {
        Draft { fields: [Vec::new(), Vec::new(), Vec::new()], lines: alloc::vec![Vec::new()], focus: 0, row: 0, col: 0, top: 0, in_reply_to: String::new(), carried: Vec::new(), esc_once: false, pick: 0, hidden: false, moved: false, file: None, start: None, lost: String::new() }
    }

    fn text(&self) -> String {
        let mut s = String::new();
        for (i, l) in self.lines.iter().enumerate() {
            if i > 0 {
                s.push('\n');
            }
            s.extend(l.iter());
        }
        s
    }

    fn is_empty(&self) -> bool {
        self.fields.iter().all(|f| f.is_empty()) && self.lines.iter().all(|l| l.is_empty())
    }

    /// P6-532: nothing written since it was opened.
    fn untouched(&self) -> bool {
        self.start.as_ref().is_some_and(|(f, l)| *f == self.fields && *l == self.lines)
    }

    fn opened(&mut self) {
        self.start = Some((self.fields.clone(), self.lines.clone()));
    }
}

/// What the button "Sterge" stands for in `ctrl`: no key sends it (Ctrl+X, the habit for "cut", must not move mail).
const TRASH: char = '\u{7f}';

struct App {
    conf: Result<Config, String>,
    /// The account shown ("" = the main one), also when it cannot be read (P6-528: Ctrl+K goes on from it).
    account: String,
    view: View,
    /// The view before writing (Esc goes back there).
    before: View,
    list: Vec<mail::Summary>,
    total: u32,
    /// The search being typed (Ctrl+F), and the one the list shows (empty = the whole folder).
    typing: Option<Vec<char>>,
    query: String,
    /// P6-TUF-110: all the messages, only the unread ones or only the starred ones (Ctrl+T; the server searches).
    filter: mail::Filter,
    /// P6-TUF-111: the UIDs chosen with Space in the list; Del, Ctrl+M, Ctrl+U and Ctrl+I then act on all of them.
    chosen: Vec<u32>,
    /// P6-538: the folder's UIDVALIDITY when the list came (the UIDs above mean nothing under another one).
    validity: u32,
    folders: Vec<mail::Folder>,
    /// P6-TUF-102: the message being moved (number, UID, the view it came from) while the folders are shown.
    moving: Option<(u32, u32, View)>,
    fsel: usize,
    ftop: usize,
    sel: usize,
    top: usize,
    /// The open message: its number (0 = a file), the raw bytes, what is shown.
    number: u32,
    raw: Vec<u8>,
    msg: Option<mail::Message>,
    lines: Vec<(String, u32)>,
    /// The line of `lines` with the first attachment (P6-TUF-114: a click on an attachment's line opens it).
    att_first: usize,
    scroll: usize,
    /// Opened on a file: Esc in the message closes the window.
    from_file: bool,
    draft: Draft,
    /// P6-TUF-107: the drafts listed by Ctrl+O: (file, To, Subject).
    drafts: Vec<(String, String, String)>,
    /// P6-TUF-106: the address book, read when the window opens and after each letter sent.
    book: Vec<String>,
    status: String,
    error: bool,
    win: Window,
    c: Canvas<'static>,
}

/// P6-TUF-106: the most people of the address book shown under "Catre".
const BOOK_ROWS: usize = 5;
/// Where that list is drawn: right under the "Catre" field.
const BOOK_Y: usize = TOP + 10 + FIELD_H - 4;
const BOOK_ROW_H: usize = LINE_H + 4;
/// P6-TUF-112: the files' list under "Atasamente": its top, and how many names it shows at once.
const FILES_Y: usize = TOP + 10 + 3 * FIELD_H - 4;
const FILE_ROWS: usize = 8;

/// The paths of "Atasamente": where each starts and the path itself. Split by commas; P6-540: a path in double quotes may
/// hold commas ("Contract, final.pdf"). The last one is what is being typed (empty after a comma).
fn path_items(f: &[char]) -> Vec<(usize, String)> {
    let mut v = Vec::new();
    let mut i = 0;
    loop {
        while f.get(i) == Some(&' ') {
            i += 1;
        }
        let start = i;
        let mut path = String::new();
        if f.get(i) == Some(&'"') {
            i += 1;
            while i < f.len() && f[i] != '"' {
                path.push(f[i]);
                i += 1;
            }
            i += 1; // the closing quote
        }
        while i < f.len() && f[i] != ',' {
            path.push(f[i]);
            i += 1;
        }
        v.push((start, path.trim().to_string()));
        if i >= f.len() {
            return v;
        }
        i += 1; // the comma
    }
}

/// `dir` + `/` + `name`, without a double slash at the root.
fn join(dir: &str, name: &str) -> String {
    if dir == "/" { format!("/{}", name) } else { format!("{}/{}", dir, name) }
}

/// The folder a path is in ("/" for "/a", "" for a bare name).
fn parent(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) => "/",
        Some(i) => &path[..i],
        None => "",
    }
}

/// The names in `dir`, folders first, then the files, each group by name; hidden names (".cos", ".unde") left out.
fn dir_entries(dir: &str) -> Vec<(String, bool)> {
    let mut buf = alloc::vec![0u8; 16 * 1024];
    let n = loop {
        let n = cyber_user::list(dir, &mut buf);
        if n < 0 {
            return Vec::new();
        }
        // P6-540: names that do not fit are left out without a word (a folder with many photos), so room for one more
        // must be left; otherwise again, with a larger buffer.
        if n as usize + 1024 <= buf.len() || buf.len() >= 4 << 20 {
            break n;
        }
        buf = alloc::vec![0u8; buf.len() * 4];
    };
    let mut v: Vec<(String, bool)> = buf[..n as usize]
        .split(|&b| b == b'\n')
        .filter_map(|l| core::str::from_utf8(l).ok())
        .filter(|l| !l.is_empty() && !l.starts_with('.'))
        .map(|l| match l.strip_suffix('/') {
            Some(d) => (d.to_string(), true),
            None => (l.to_string(), false),
        })
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    v
}

/// Where the address being typed starts: after the last comma outside quotes and `<>` (as `mail::address_list` splits).
fn last_item(f: &[char]) -> usize {
    let (mut quoted, mut angle, mut esc, mut start) = (false, false, false, 0);
    for (i, &c) in f.iter().enumerate() {
        match c {
            _ if esc => esc = false,
            '\\' if quoted => esc = true,
            '"' if !angle => quoted = !quoted,
            '<' if !quoted => angle = true,
            '>' if !quoted => angle = false,
            ',' if !quoted && !angle => start = i + 1,
            _ => {}
        }
    }
    while start < f.len() && f[start] == ' ' {
        start += 1;
    }
    start
}

/// P6-532: a header's text on one line. An encoded subject may hide a line break; in a draft file what follows it would
/// read as another line of the head ("Catre: ..."), and the letter would go to whoever the sender chose.
fn one_line(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// What a draft file holds.
pub struct Kept {
    /// To, Subject, Attachments.
    pub fields: [String; 3],
    reply: String,
    /// The names of the forwarded letter's attachments, which are not in the file.
    lost: String,
    /// P6-532: the account it was written in ("" = the main one); None = a file without a head (written by hand).
    account: Option<String>,
    text: String,
}

/// P6-TUF-107: a draft file as `give_up` writes it: "Catre:", "Subiect:", "Atasamente:" (maybe "Cont:", "Raspuns la:" and
/// the note on a forwarded letter's attachments), a blank line, the text. A file that does not start so (written by hand)
/// is all text. P6-532: each line of the head counts once, the first time.
pub fn parse_draft(t: &str) -> Kept {
    const HEAD: [&str; 6] = ["Catre:", "Subiect:", "Atasamente:", "Cont:", "Raspuns la:", "Ramase doar in scrisoarea redirectionata:"];
    let mut found: [Option<String>; 6] = Default::default();
    let mut rest = t;
    while !rest.is_empty() {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        let line = line.trim_end_matches('\r');
        let head = found.iter().any(|f| f.is_some());
        if head && line.is_empty() {
            rest = after;
            break;
        }
        let Some((i, v)) = HEAD.iter().enumerate().find_map(|(i, p)| Some((i, line.strip_prefix(p)?))) else { break };
        if found[i].is_none() {
            found[i] = Some(v.strip_prefix(' ').unwrap_or(v).to_string());
        }
        rest = after;
    }
    let head = found.iter().any(|f| f.is_some());
    let text = rest.strip_suffix('\n').unwrap_or(rest).replace('\r', "");
    let [to, subject, files, account, reply, lost] = found.map(|f| f.unwrap_or_default());
    Kept { fields: [to, subject, files], reply, lost, account: head.then_some(account), text }
}

/// P6-532: where the writing goes on in an opened draft: the end of what the person wrote, above the signature, the quoted
/// letter or the forwarded one (not after them): (row, column).
fn writing_end(lines: &[Vec<char>]) -> (usize, usize) {
    let is = |i: usize, p: &str| lines[i].iter().collect::<String>().starts_with(p);
    let end = (0..lines.len())
        .find(|&i| {
            lines[i].iter().copied().eq("-- ".chars())
                || is(i, "---------- Scrisoare redirectionata")
                || (i + 1 < lines.len() && is(i + 1, ">") && lines[i].iter().collect::<String>().ends_with(" a scris:"))
        })
        .unwrap_or(lines.len());
    if end == lines.len() {
        return (end - 1, lines[end - 1].len());
    }
    let row = (0..end).rev().find(|&i| !lines[i].is_empty()).unwrap_or(0);
    (row, if end == 0 { 0 } else { lines[row].len() })
}

/// A draft is read up to this size.
const DRAFT_MAX: usize = 1 << 20;

/// P6-TUF-107: the drafts in <stick or disk>/email/ciorne, newest first: (file, To, Subject).
pub fn draft_files() -> Vec<(String, String, String)> {
    let dir = format!("{}/email/ciorne", root());
    let mut buf = alloc::vec![0u8; 32 * 1024];
    let n = cyber_user::list(&dir, &mut buf);
    if n <= 0 {
        return Vec::new();
    }
    let mut names: Vec<&str> = core::str::from_utf8(&buf[..n as usize]).unwrap_or("").lines().filter(|l| l.starts_with("ciorna-") && l.ends_with(".txt")).collect();
    names.sort_by_key(|n| (n.len(), *n));
    names.reverse();
    names
        .iter()
        .map(|name| {
            let path = format!("{}/{}", dir, name);
            let raw = read_file(&path, DRAFT_MAX).unwrap_or_default();
            let [to, subject, _] = parse_draft(&String::from_utf8_lossy(&raw)).fields;
            (path, to, subject)
        })
        .collect()
}

/// P6-TUF-107: a draft that is done with goes to ciorne/<sub> (out of the list; nothing is deleted). Returns where.
fn put_away(path: &str, sub: &str) -> Result<String, String> {
    let (dir, name) = path.rsplit_once('/').ok_or("cale gresita")?;
    let to_dir = format!("{}/{}", dir, sub);
    ensure_dir(&to_dir)?;
    let stem = name.strip_suffix(".txt").unwrap_or(name);
    let to = (1..1000)
        .map(|n| if n == 1 { format!("{}/{}", to_dir, name) } else { format!("{}/{}-{}.txt", to_dir, stem, n) })
        .find(|p| cyber_user::stat(p) == cyber_user::E_NOT_FOUND)
        .ok_or("prea multe ciorne")?;
    let r = cyber_user::rename(path, &to);
    if r < 0 {
        return Err(format!("{}: {}", path, error_text(r)));
    }
    let _ = cyber_user::sync(&to); // P6-532: a letter sent must not be back among the drafts after a power cut
    Ok(to)
}

/// The stick when it is there, else the disk.
pub fn root() -> &'static str {
    if cyber_user::fs_space("/usb").is_ok() { "/usb" } else { "/disk" }
}

pub fn ensure_dir(dir: &str) -> Result<(), String> {
    if cyber_user::stat(dir) == cyber_user::E_NOT_FOUND {
        let r = cyber_user::create(dir, true);
        if r < 0 {
            return Err(format!("{}: {}", dir, error_text(r)));
        }
    }
    Ok(())
}

/// `text` broken into lines of at most `cols` characters, at spaces where it can.
fn wrap(text: &str, cols: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest: Vec<char> = line.trim_end_matches('\r').replace('\t', "    ").chars().collect();
        while rest.len() > cols {
            let cut_at = rest[..=cols].iter().rposition(|&c| c == ' ').filter(|&p| p > cols / 3).unwrap_or(cols);
            out.push(rest[..cut_at].iter().collect());
            let skip = if rest.get(cut_at) == Some(&' ') { cut_at + 1 } else { cut_at };
            rest.drain(..skip);
        }
        out.push(rest.into_iter().collect());
    }
    out
}

impl App {
    fn say(&mut self, s: String, error: bool) {
        println!("email: fereastra: {}", s);
        self.status = s;
        self.error = error;
    }

    /// Shows `what` in the status bar before a slow step (the network).
    fn busy(&mut self, what: &str) {
        self.status = what.to_string();
        self.error = false;
        self.draw();
    }

    fn load_list(&mut self) {
        if let Err(e) = &self.conf {
            let e = e.clone();
            self.say(e, true);
            return;
        }
        self.chosen.clear(); // another list (or the same one again): the choice was for what was shown
        let whole = self.query.is_empty() && self.filter == mail::Filter::All;
        self.busy(if whole { "Se incarca lista..." } else { "Se cauta..." });
        let Ok(conf) = &self.conf else { return };
        let r = if whole {
            imap_session(conf, |imap| {
                let total = imap.exists;
                seen_now(conf, imap);
                let first = if total > SHOWN { total - SHOWN + 1 } else { 1 };
                let mut l = if total == 0 { Vec::new() } else { imap.summaries(first, total)? };
                l.reverse();
                Ok((total as usize, l, imap.uid_validity))
            })
        } else {
            search(conf, &self.query, self.filter, SHOWN as usize)
        };
        match r {
            Ok((total, l, validity)) => {
                self.validity = validity;
                let folder = self.conf.as_ref().map(|c| c.folder.clone()).unwrap_or_default();
                self.total = total as u32;
                self.list = l;
                self.sel = 0;
                self.top = 0;
                // Only unread ones listed: saying how many of them are unread says nothing more.
                let unread = if self.filter == mail::Filter::Unread { String::new() } else { unread_text(&self.list, total) };
                if self.query.is_empty() {
                    self.say(format!("{} scrisori{} in {}{}", total, filter_text(self.filter), folder, unread), false);
                } else {
                    let q = self.query.clone();
                    let only = match self.filter {
                        mail::Filter::All => "",
                        mail::Filter::Unread => ", doar necitite",
                        mail::Filter::Starred => ", doar cu stea",
                    };
                    self.say(format!("{} scrisori cu \"{}\" in {}{}{}", total, q, folder, only, unread), false);
                }
            }
            Err(e) => self.say(e, true),
        }
    }

    /// Loads another list (a folder, a search): the old one goes first, so that when the new one does not come, no
    /// message of the old list stays under the new name (the numbers would mean other messages there).
    fn load_other(&mut self) {
        self.list.clear();
        self.total = 0;
        self.sel = 0;
        self.top = 0;
        self.load_list();
    }

    fn load_folders(&mut self) {
        if self.conf.is_err() {
            return self.load_list(); // says why
        }
        self.busy("Se incarca dosarele...");
        let Ok(conf) = &self.conf else { return };
        match folders(conf) {
            Ok(f) => {
                let current = conf.folder.clone();
                self.fsel = f.iter().position(|d| d.name == current).unwrap_or(0);
                self.ftop = 0;
                self.folders = f;
                self.moving = None;
                self.view = View::Folders;
                let n = self.folders.len();
                self.say(format!("{} dosare", n), false);
            }
            Err(e) => self.say(e, true),
        }
    }

    /// Esc / Inapoi in the folders: a move given up goes back where it started.
    fn leave_folders(&mut self) {
        self.view = match self.moving.take() {
            Some((_, _, back)) => {
                self.say("mutarea anulata".to_string(), false);
                back
            }
            None => View::List,
        };
    }

    fn open_folder(&mut self) {
        let Some(name) = self.folders.get(self.fsel).map(|f| f.name.clone()) else { return };
        if self.moving.is_some() {
            return self.move_to(Some(name));
        }
        if let Ok(c) = &mut self.conf {
            c.folder = name;
        }
        self.query.clear();
        self.typing = None;
        self.view = View::List;
        self.load_other();
    }

    fn show(&mut self, raw: Vec<u8>) {
        let m = mail::parse(&raw);
        let mut lines: Vec<(String, u32)> = Vec::new();
        for (label, v) in [("De la:   ", &m.from), ("Catre:   ", &m.to), ("Cc:      ", &m.cc), ("Data:    ", &m.date), ("Subiect: ", &m.subject)] {
            if !v.is_empty() || label.starts_with("De") || label.starts_with("Sub") {
                for (i, l) in wrap(&format!("{}{}", label, v), COLS).into_iter().enumerate() {
                    lines.push((if i == 0 { l } else { format!("         {}", l) }, SOFT));
                }
            }
        }
        if !m.attachments.is_empty() {
            lines.push((format!("Atasamente: {} (clic sau 1-9 deschide unul, Ctrl+S le salveaza)", m.attachments.len()), SOFT));
            self.att_first = lines.len();
            for (i, a) in m.attachments.iter().enumerate() {
                // In the buttons' colour: a click on the line opens it.
                lines.push((cut(&format!("  [{}] {} ({}, {})", i + 1, a.name, a.ctype, size_text(a.data.len() as u64)), COLS), BUTTON));
            }
        }
        lines.push((String::new(), TEXT));
        for l in wrap(m.text.trim_end(), COLS) {
            let colour = if l.starts_with('>') { QUOTE } else { TEXT };
            lines.push((l, colour));
        }
        if m.from_html {
            lines.push((String::new(), TEXT));
            lines.push(("(textul vine din HTML, fara aspectul lui)".to_string(), SOFT));
        }
        self.lines = lines;
        self.scroll = 0;
        self.raw = raw;
        self.msg = Some(m);
        self.view = View::Read;
    }

    fn open_selected(&mut self) {
        let Some((n, uid)) = self.list.get(self.sel).map(|s| (s.number, s.uid)) else { return };
        if self.conf.is_err() {
            return;
        }
        self.busy("Se deschide scrisoarea...");
        let Ok(conf) = &self.conf else { return };
        // P6-TUF-103: opened = read (the UID checked, so the mark never lands on another message).
        match read_message(conf, n, (uid != 0).then_some(uid)) {
            Ok((raw, seen, note)) => {
                self.number = n;
                self.show(raw);
                let subject = self.msg.as_ref().map(|m| m.subject.clone()).unwrap_or_default();
                let atts = self.msg.as_ref().map_or(0, |m| m.attachments.len());
                // What the server says, not only what changed now: read on the phone meanwhile = no dot either.
                if let Some(s) = self.list.get_mut(self.sel) {
                    s.seen = seen;
                }
                let extra = note.map(|t| format!("; {}", t)).unwrap_or_default();
                self.say(format!("scrisoarea {}: {} ({} atasamente){}", n, subject, atts, extra), false);
            }
            Err(e) => self.say(e, true),
        }
    }

    /// Ctrl+K: the next account (the main one, then `email-<nume>.conf` by name, then the main one again), its INBOX.
    fn next_account(&mut self) {
        let names = account_names();
        if names.is_empty() && self.account.is_empty() {
            self.say("un singur cont (altul: /usb/email-<nume>.conf, vezi ajutor email)".to_string(), false);
            return;
        }
        let next = names.iter().find(|n| self.account.is_empty() || **n > self.account).cloned(); // sorted
        self.use_account(next.unwrap_or_default());
    }

    /// The account `name` ("" = the main one), with its list.
    fn use_account(&mut self, name: String) {
        self.conf = config_named(if name.is_empty() { None } else { Some(&name) });
        self.account = name;
        self.query.clear();
        self.typing = None;
        self.view = View::List;
        if let Ok(c) = &self.conf {
            let who = if c.account.is_empty() { "principal".to_string() } else { c.account.clone() };
            println!("email: fereastra: contul {} ({})", who, c.user);
        }
        self.load_other();
    }

    /// Ctrl+U: read <-> unread for the open message or the selected one (P6-TUF-103).
    fn toggle_seen(&mut self) {
        if self.many() {
            // Any of them unread: all read; all read already: all unread.
            let on = self.list.iter().any(|s| self.chosen.contains(&s.uid) && !s.seen);
            return self.act_on_chosen(Many::Seen(on));
        }
        let Some((n, uid)) = self.target() else { return self.no_target() };
        let Some(seen) = self.list.iter().find(|s| s.number == n).map(|s| !s.seen) else { return };
        if self.conf.is_err() {
            return;
        }
        self.busy("Se schimba semnul...");
        let Ok(conf) = &self.conf else { return };
        match set_seen(conf, n, Some(uid), seen) {
            Ok(t) => {
                if let Some(s) = self.list.iter_mut().find(|s| s.number == n) {
                    s.seen = seen;
                }
                self.say(t, false);
            }
            Err(e) => self.say(e, true),
        }
    }

    /// Ctrl+I: the star (important) on <-> off, for the open message or the selected one (P6-TUF-109).
    fn toggle_flagged(&mut self) {
        if self.many() {
            let on = self.list.iter().any(|s| self.chosen.contains(&s.uid) && !s.flagged);
            return self.act_on_chosen(Many::Flagged(on));
        }
        let Some((n, uid)) = self.target() else { return self.no_target() };
        let Some(on) = self.list.iter().find(|s| s.number == n).map(|s| !s.flagged) else { return };
        if self.conf.is_err() {
            return;
        }
        self.busy("Se schimba steaua...");
        let Ok(conf) = &self.conf else { return };
        match set_flagged(conf, n, Some(uid), on) {
            Ok(t) => {
                if let Some(s) = self.list.iter_mut().find(|s| s.number == n) {
                    s.flagged = on;
                }
                self.say(t, false);
            }
            Err(e) => self.say(e, true),
        }
    }

    /// P6-TUF-111: whether the list's keys act on the chosen messages (some chosen, the list shown).
    fn many(&self) -> bool {
        self.view == View::List && !self.chosen.is_empty()
    }

    /// Space: the selected message chosen or not, then the next row (so Space Space Space chooses three).
    fn choose(&mut self) {
        let Some(s) = self.list.get(self.sel) else { return };
        if s.uid == 0 {
            return;
        }
        match self.chosen.iter().position(|&u| u == s.uid) {
            Some(i) => {
                self.chosen.remove(i);
            }
            None => self.chosen.push(s.uid),
        }
        if self.sel + 1 < self.list.len() {
            self.sel += 1;
        }
        self.say_chosen();
    }

    /// Ctrl+A: every message of the list chosen; again (all chosen already) = none.
    fn choose_all(&mut self) {
        if !self.list.is_empty() && self.list.iter().all(|s| self.chosen.contains(&s.uid)) {
            self.chosen.clear();
        } else {
            self.chosen = self.list.iter().map(|s| s.uid).filter(|&u| u != 0).collect();
        }
        self.say_chosen();
    }

    fn say_chosen(&mut self) {
        let t = match self.chosen.len() {
            0 => "nicio scrisoare aleasa".to_string(),
            1 => "1 scrisoare aleasa".to_string(),
            n => format!("{} scrisori alese", n),
        };
        self.say(t, false);
    }

    /// P6-TUF-111: `what` on every chosen message, in one session; then the list again (the choice goes). P6-538: refused
    /// (an account without a trash, say), what is still in the list stays chosen, so another key can be tried.
    fn act_on_chosen(&mut self, what: Many) {
        if self.conf.is_err() {
            return;
        }
        self.busy("Se lucreaza pe scrisorile alese...");
        let Ok(conf) = &self.conf else { return };
        let uids = self.chosen.clone();
        let r = act_on_many(conf, &uids, self.validity, &what);
        let sel = self.sel;
        self.view = View::List;
        match r {
            Ok(t) => {
                self.load_list();
                self.sel = sel.min(self.list.len().saturating_sub(1));
                self.say(t, false);
            }
            // Nothing done, or done in part: the list as the server has it now, and why.
            Err(e) => {
                let validity = self.validity;
                self.load_list();
                self.sel = sel.min(self.list.len().saturating_sub(1));
                if self.validity == validity {
                    self.chosen = uids.into_iter().filter(|u| self.list.iter().any(|s| s.uid == *u)).collect();
                }
                self.say(e, true);
            }
        }
    }

    /// Ctrl+T: all -> only unread -> only starred -> all (P6-TUF-110). A search typed before stays, inside the filter.
    fn next_filter(&mut self) {
        self.filter = match self.filter {
            mail::Filter::All => mail::Filter::Unread,
            mail::Filter::Unread => mail::Filter::Starred,
            mail::Filter::Starred => mail::Filter::All,
        };
        self.load_other();
    }

    /// The message Delete / Ctrl+M act on: the open one, else the one selected in the list: (number, UID).
    fn target(&self) -> Option<(u32, u32)> {
        let n = if self.view == View::Read { self.number } else { self.list.get(self.sel)?.number };
        let s = self.list.iter().find(|s| s.number == n)?;
        (s.uid != 0).then_some((n, s.uid))
    }

    fn no_target(&mut self) {
        if self.from_file {
            self.say("scrisoarea e deschisa dintr-un fisier, nu din casuta postala".to_string(), true);
        }
    }

    /// P6-TUF-102: the message to `dest` (None = the trash), then the list again, where it was.
    fn move_to(&mut self, dest: Option<String>) {
        // P6-TUF-111: number 0 = the chosen messages (Ctrl+M with a choice), Del on a choice.
        if matches!(self.moving, Some((0, _, _))) || self.moving.is_none() && self.many() {
            self.moving = None;
            return self.act_on_chosen(Many::Move(dest));
        }
        let Some((n, uid, back)) = self.moving.take().or_else(|| self.target().map(|(n, u)| (n, u, self.view))) else {
            return self.no_target();
        };
        if self.conf.is_err() {
            return;
        }
        self.busy(if dest.is_none() { "Se muta in cos..." } else { "Se muta..." });
        let Ok(conf) = &self.conf else { return };
        match move_message(conf, n, Some(uid), dest.as_deref()) {
            Ok(t) => {
                let sel = self.sel;
                self.view = View::List;
                self.load_list();
                self.sel = sel.min(self.list.len().saturating_sub(1));
                self.say(t, false);
            }
            Err(e) => {
                self.view = back;
                self.say(e, true);
            }
        }
    }

    /// Ctrl+M: the folders, to choose where the message goes.
    fn start_move(&mut self) {
        let t = if self.many() { Some((0, 0)) } else { self.target() };
        let Some(t) = t else { return self.no_target() };
        let back = self.view;
        self.load_folders();
        if self.view == View::Folders {
            self.moving = Some((t.0, t.1, back));
            self.say("alege dosarul si apasa Enter (Esc renunta)".to_string(), false);
        } else {
            self.view = back;
        }
    }

    fn save_attachments(&mut self) {
        let Some(m) = &self.msg else { return };
        if m.attachments.is_empty() {
            self.say("scrisoarea nu are atasamente".to_string(), false);
            return;
        }
        let dir = format!("{}/primite", root());
        if let Err(e) = ensure_dir(&dir) {
            self.say(e, true);
            return;
        }
        let (mut saved, mut problems) = (0, Vec::new());
        for a in &m.attachments {
            let path = format!("{}/{}", dir, a.name);
            match write_new(&path, &a.data) {
                Ok(()) => saved += 1,
                Err(e) => problems.push(e),
            }
        }
        let _ = cyber_user::sync(&dir);
        if problems.is_empty() {
            self.say(format!("{} atasamente salvate in {}", saved, dir), false);
        } else {
            self.say(format!("{} salvate in {}; {}", saved, dir, problems.join("; ")), true);
        }
    }

    /// P6-TUF-113: attachment `i` of the open message, opened in the program for its kind (as Files does): first kept in
    /// <stick or disk>/email/deschise (the same bytes there already are used again, other bytes get "-2", "-3" ...).
    /// P6-541: a program or a program package is never opened from a letter, nor kept by this key, whatever its name says
    /// (Files starts an ELF named "factura.pdf"); Ctrl+S still saves it, as a choice.
    fn open_attachment(&mut self, i: usize) {
        let Some(m) = &self.msg else { return };
        let Some(a) = m.attachments.get(i) else {
            let n = m.attachments.len();
            let said = match n {
                0 => "scrisoarea nu are atasamente".to_string(),
                1 => "scrisoarea are un singur atasament (tasta 1)".to_string(),
                _ => format!("scrisoarea are {} atasamente (1-{})", n, n),
            };
            return self.say(said, false);
        };
        let (name, data) = (mail::clean_name(&a.name), a.data.clone());
        if data.starts_with(b"\x7fELF") || cyber_user::opener::app_for(&name) == "/bin/modules" {
            return self.say(format!("{}: e un program, nu un document; nu il deschid din scrisoare (Ctrl+S doar il salveaza)", name), true);
        }
        self.busy("Se deschide atasamentul...");
        let dir = format!("{}/email/deschise", root());
        if let Err(e) = ensure_dir(&format!("{}/email", root())).and_then(|_| ensure_dir(&dir)) {
            return self.say(e, true);
        }
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{}", e)),
            _ => (name.clone(), String::new()),
        };
        let mut path = String::new();
        for n in 1..100 {
            let p = if n == 1 { format!("{}/{}", dir, name) } else { format!("{}/{}-{}{}", dir, stem, n, ext) };
            if cyber_user::stat(&p) == cyber_user::E_NOT_FOUND {
                if let Err(e) = write_new(&p, &data) {
                    return self.say(e, true);
                }
                let _ = cyber_user::sync(&dir);
                path = p;
                break;
            }
            // The size first: an older copy of another size need not be read (a big one, from a slow stick).
            if cyber_user::stat(&p) == data.len() as i64 && read_file(&p, data.len()).is_ok_and(|d| d == data) {
                path = p;
                break;
            }
        }
        if path.is_empty() {
            return self.say(format!("{}: prea multe copii in {}", name, dir), true);
        }
        let app = cyber_user::opener::app_for(&path);
        // The editor is for text only; anything else is kept and said so.
        let head = &data[..data.len().min(1024)];
        if app == "/bin/editor" && (head.contains(&0) || core::str::from_utf8(head).is_err_and(|e| e.error_len().is_some())) {
            return self.say(format!("{}: niciun program pentru el inca; pastrat in {}", name, path), false);
        }
        let r = cyber_user::spawn_with(app, &path);
        if r < 0 {
            self.say(format!("{} nu porneste: {}", app.trim_start_matches("/bin/"), error_text(r)), true);
        } else {
            self.say(format!("deschis cu {}: {}", app.trim_start_matches("/bin/"), path), false);
        }
    }

    fn save_message(&mut self) {
        if self.number == 0 {
            self.say("scrisoarea e deja un fisier".to_string(), false);
            return;
        }
        let dir = format!("{}/email", root());
        if let Err(e) = ensure_dir(&dir) {
            self.say(e, true);
            return;
        }
        let path = format!("{}/scrisoare-{}.eml", dir, self.number);
        match write_new(&path, &self.raw) {
            Ok(()) => {
                let _ = cyber_user::sync(&path);
                self.say(format!("salvata in {}", path), false)
            }
            Err(e) => self.say(e, true),
        }
    }

    fn write_new_draft(&mut self) {
        // P6-532: Ctrl+N while writing threw away what was written, without a word.
        if self.view == View::Write && !self.draft.is_empty() && !self.draft.untouched() {
            return self.say("ai o scrisoare inceputa: Ctrl+T o trimite, Esc de doua ori o pastreaza".to_string(), true);
        }
        // A letter begun while choosing where to move one: the move is given up (P6-520; left waiting, the next Delete
        // would have moved that message, not the one on the screen).
        self.before = match (self.moving.take(), self.view) {
            (Some((_, _, back)), _) => back,
            (None, View::Write) => self.before,
            (None, v) => v,
        };
        self.draft = Draft::new();
        let block = self.signature_block();
        if !block.is_empty() {
            self.draft.lines.push(Vec::new());
            self.draft.lines.extend(block);
        }
        self.draft.opened();
        self.view = View::Write;
        if !self.error {
            self.status = "Tab: campul urmator  Ctrl+T: trimite  Esc: renunta".to_string();
        }
    }

    /// P6-TUF-108: the lines of the signature block a new letter, a reply or a forward starts with (the `-- ` line, then
    /// the signature); none when the account has no `semnatura`. A signature that cannot be read is said on the bar and
    /// left out: the letter can still be written.
    fn signature_block(&mut self) -> Vec<Vec<char>> {
        self.error = false;
        let Ok(c) = &self.conf else { return Vec::new() };
        match signature(c) {
            Ok(sig) => signature_block(&sig).iter().map(|l| l.chars().collect()).collect(),
            Err(e) => {
                self.say(format!("{}; scrisoarea pleaca fara ea", e), true);
                Vec::new()
            }
        }
    }

    /// Ctrl+R: to the one who wrote; Ctrl+A (`all`): to everyone of the message too (P6-TUF-104).
    fn answer(&mut self, all: bool) {
        let block = self.signature_block();
        let Some(m) = &self.msg else { return };
        let mut d = Draft::new();
        let to = match &self.conf {
            Ok(c) if all => reply_all(c, m),
            _ => reply_one(m),
        };
        d.fields[0] = one_line(&to).chars().collect();
        let subject = if m.subject.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("re:")) { m.subject.clone() } else { format!("Re: {}", m.subject) };
        d.fields[1] = one_line(&subject).chars().collect();
        d.in_reply_to = raw_header(m, "message-id");
        let mut lines: Vec<Vec<char>> = alloc::vec![Vec::new(), Vec::new()];
        if !block.is_empty() {
            // The signature above the quoted letter, where the answer is written (the cursor is on the first line).
            lines.extend(block);
            lines.push(Vec::new());
        }
        lines.push(format!("{}, {} a scris:", m.date, m.from).chars().collect());
        for l in m.text.trim_end().lines().take(500) {
            let l = l.trim_end_matches('\r');
            lines.push(if l.is_empty() { ">".chars().collect() } else { format!("> {}", l).chars().collect() });
        }
        d.lines = lines;
        d.focus = 3;
        self.before = self.view;
        self.draft = d;
        self.view = View::Write;
        if !self.error {
            self.say(format!("raspuns catre {}", to), false);
        }
    }

    /// Ctrl+G: the open message to someone else, with its attachments; the cursor waits in "Catre".
    fn forward(&mut self) {
        let block = self.signature_block();
        let Some(m) = &self.msg else { return };
        let mut d = Draft::new();
        d.fields[1] = one_line(&forward_subject(m)).chars().collect();
        d.lines = forward_text(m, "").lines().map(|l| l.chars().collect()).collect();
        if !block.is_empty() {
            // A line to write on, the signature, then the forwarded letter (whose text starts with an empty line).
            d.lines.splice(0..0, core::iter::once(Vec::new()).chain(block));
        }
        d.carried = carried(m);
        d.focus = 0;
        let n = d.carried.len();
        self.before = self.view;
        self.draft = d;
        self.view = View::Write;
        if !self.error {
            self.say(format!("redirectionare: scrie destinatarul ({} atasamente din scrisoare merg si ele)", n), false);
        }
    }

    /// Ctrl+O: the list of the drafts.
    fn load_drafts(&mut self) {
        self.drafts = draft_files();
        if self.drafts.is_empty() {
            self.say(format!("nicio ciorna in {}/email/ciorne", root()), false);
            return;
        }
        self.fsel = 0;
        self.ftop = 0;
        self.view = View::Drafts;
        let n = self.drafts.len();
        self.say(format!("{} ciorne", n), false);
    }

    /// Enter on a draft: it is written again, as it was kept.
    fn open_draft(&mut self) {
        let Some((path, _, _)) = self.drafts.get(self.fsel).cloned() else { return };
        let raw = match read_file(&path, DRAFT_MAX) {
            Ok(r) => r,
            Err(e) => return self.say(e, true),
        };
        let kept = parse_draft(&String::from_utf8_lossy(&raw));
        // P6-532: it goes from the address it was written from, not from the account shown now.
        let mut other = None;
        if let Some(a) = kept.account.filter(|a| *a != self.account) {
            let name = if a.is_empty() { "principal".to_string() } else { a.clone() };
            match config_named(if a.is_empty() { None } else { Some(&a) }) {
                Ok(_) => {
                    self.use_account(a);
                    other = Some((format!("; din contul {}", name), false));
                }
                Err(e) => other = Some((format!("; scrisa in contul {}, care nu merge ({}): ar pleca din cel de acum", name, e), true)),
            }
        }
        let mut d = Draft::new();
        for (f, v) in d.fields.iter_mut().zip(kept.fields.iter()) {
            *f = v.chars().collect();
        }
        d.lines = kept.text.split('\n').map(|l| l.chars().collect()).collect();
        d.in_reply_to = kept.reply;
        d.lost = kept.lost;
        d.focus = if d.fields[0].is_empty() { 0 } else { 3 };
        (d.row, d.col) = writing_end(&d.lines);
        d.file = Some(path.clone());
        d.opened();
        let mut said = format!("ciorna {}", path);
        if !d.lost.is_empty() {
            said.push_str(&format!("; atasamentele scrisorii redirectionate nu mai sunt aici ({})", d.lost));
        }
        self.draft = d;
        self.before = View::List;
        self.view = View::Write;
        let (more, bad) = other.unwrap_or_default();
        self.say(said + &more, bad);
    }

    /// P6-TUF-106: the people of the address book for the address being typed in "Catre" (empty when another field
    /// has the cursor, nothing is typed after the last comma, or Esc hid them).
    fn suggestions(&self) -> Vec<String> {
        let d = &self.draft;
        if self.view != View::Write || d.focus != 0 || d.hidden {
            return Vec::new();
        }
        let start = last_item(&d.fields[0]);
        let typed: String = d.fields[0][start..].iter().collect();
        let before: String = d.fields[0][..start].iter().collect();
        let mut taken: Vec<String> = mail::address_list(&before).iter().filter_map(|i| mail::addr_spec(i)).collect();
        taken.extend(mail::addr_spec(&typed)); // P6-531: already written whole, nothing to propose
        book_matches(&self.book, &typed, &taken, BOOK_ROWS)
    }

    /// P6-531: the row Tab / Enter would take. None when the address typed is already a whole one (`ana@firma.ro` while the
    /// book has `ana@firma.ro.com`): Tab then goes to the next field, as it always did; an arrow still chooses.
    fn chosen(&self, found: usize) -> Option<usize> {
        let d = &self.draft;
        let typed: String = d.fields[0][last_item(&d.fields[0])..].iter().collect();
        if found == 0 || (!d.moved && mail::addr_spec(&typed).is_some()) { None } else { Some(d.pick.min(found - 1)) }
    }

    /// The chosen person takes the place of what was typed; ", " after it, for the next one.
    fn take_suggestion(&mut self, entry: &str) {
        let f = &mut self.draft.fields[0];
        f.truncate(last_item(f));
        if f.last().is_some_and(|&c| c != ' ') {
            f.push(' ');
        }
        f.extend(entry.chars());
        f.extend(", ".chars());
        (self.draft.pick, self.draft.moved) = (0, false);
        self.say(format!("din agenda: {}", entry), false);
    }

    /// P6-TUF-112: the folder whose files drop down under "Atasamente", and the start of the name typed in it. Nothing
    /// typed: the folder of the last file taken, or the stick (the disk). A name without a folder is looked for there too.
    fn file_place(&self) -> (String, String) {
        let mut items = path_items(&self.draft.fields[2]);
        let typed = items.pop().unwrap_or_default().1;
        if let Some(i) = typed.rfind('/') {
            let dir = parent(&typed);
            return (if dir.is_empty() { "/".to_string() } else { dir.to_string() }, typed[i + 1..].to_string());
        }
        let last = items.iter().rev().map(|(_, p)| p.as_str()).find(|p| p.starts_with('/'));
        let dir = last.map(parent).filter(|d| !d.is_empty()).unwrap_or(root());
        (dir.to_string(), typed)
    }

    /// P6-TUF-112: what the list under "Atasamente" shows: ".." (when not at the root and nothing is typed), then the
    /// folders and files whose names start with what is typed (any case); the files already taken are left out, and so is
    /// the account's password (P6-540: one key would have mailed it). P6-540: empty when the path typed is a whole file's
    /// ("/usb/poza" must not become "/usb/poza.png" at Tab).
    fn files(&self) -> Vec<(String, bool)> {
        let d = &self.draft;
        if self.view != View::Write || d.focus != 2 || d.hidden {
            return Vec::new();
        }
        let (dir, typed) = self.file_place();
        let mut items = path_items(&d.fields[2]);
        let last = items.pop().unwrap_or_default().1;
        let names = dir_entries(&dir);
        if last.contains('/') && names.iter().any(|(n, folder)| !folder && *n == typed) {
            return Vec::new();
        }
        let typed = typed.to_lowercase();
        let password = self.conf.as_ref().map_or("", |c| c.password_file.as_str());
        let mut v: Vec<(String, bool)> = Vec::new();
        if dir != "/" && typed.is_empty() {
            v.push(("..".to_string(), true));
        }
        v.extend(names.into_iter().filter(|(n, folder)| {
            let path = join(&dir, n);
            n.to_lowercase().starts_with(&typed) && (*folder || !(is_password(&path, password) || items.iter().any(|(_, p)| *p == path)))
        }));
        v
    }

    /// P6-TUF-112: the row Enter / Tab would take: none until an arrow chose one or a name is being typed. P6-540: a name
    /// typed whole is that row, wherever it is in the list (without its folder it could not be sent).
    fn file_chosen(&self, found: &[(String, bool)]) -> Option<usize> {
        let d = &self.draft;
        if found.is_empty() {
            return None;
        }
        if !d.moved {
            let typed = self.file_place().1;
            if typed.is_empty() {
                return None;
            }
            if let Some(i) = found.iter().position(|(n, _)| *n == typed) {
                return Some(i);
            }
        }
        Some(d.pick.min(found.len() - 1))
    }

    /// P6-TUF-112: a file takes the place of what was typed, with ", " after it (the list starts again for the next
    /// one); a folder is opened (its path and "/"), ".." goes one folder up.
    fn take_file(&mut self, name: &str, folder: bool) {
        let (dir, _) = self.file_place();
        let path = match name {
            ".." => {
                let up = parent(&dir);
                if up == "/" || up.is_empty() { "/".to_string() } else { format!("{}/", up) }
            }
            _ if folder => format!("{}/", join(&dir, name)),
            _ => join(&dir, name),
        };
        let f = &mut self.draft.fields[2];
        f.truncate(path_items(f).last().map_or(0, |i| i.0));
        if f.last().is_some_and(|&c| c != ' ') {
            f.push(' ');
        }
        // P6-540: a comma in a name would split the path in two; in a folder, the quote stays open for what follows.
        let quoted = path.contains(',');
        if quoted {
            f.push('"');
        }
        f.extend(path.chars());
        if quoted && !folder {
            f.push('"');
        }
        if folder {
            let shown = path.trim_end_matches('/');
            self.say(format!("dosarul {}", if shown.is_empty() { "/" } else { shown }), false);
        } else {
            f.extend(", ".chars());
            let n = path_items(f).iter().filter(|(_, p)| !p.is_empty()).count();
            self.say(format!("atasat: {} ({} {})", name, n, if n == 1 { "fisier" } else { "fisiere" }), false);
        }
        (self.draft.pick, self.draft.moved) = (0, false);
    }

    fn send(&mut self) {
        if let Err(e) = &self.conf {
            let e = e.clone();
            self.say(e, true);
            return;
        }
        let to: String = self.draft.fields[0].iter().collect();
        let subject: String = self.draft.fields[1].iter().collect();
        if to.trim().is_empty() {
            self.say("lipseste destinatarul (Catre)".to_string(), true);
            return;
        }
        let items = path_items(&self.draft.fields[2]);
        let paths: Vec<&str> = items.iter().map(|(_, p)| p.as_str()).filter(|p| !p.is_empty()).collect();
        // P6-540: a folder opened in the list and left there.
        if let Some(dir) = paths.iter().find(|p| p.ends_with('/')) {
            let t = format!("la Atasamente a ramas un dosar, nu un fisier: {} (alege un fisier din el sau sterge-l)", dir);
            return self.say(t, true);
        }
        let password = self.conf.as_ref().map_or(String::new(), |c| c.password_file.clone());
        let atts = match read_attachments(&paths, &password) {
            Ok(a) => self.draft.carried.iter().cloned().chain(a).collect::<Vec<_>>(),
            Err(e) => {
                self.say(e, true);
                return;
            }
        };
        let text = self.draft.text();
        let in_reply_to = self.draft.in_reply_to.clone();
        self.busy("Se trimite...");
        let Ok(conf) = &self.conf else { return };
        match send_message(conf, &to, &subject, &text, &atts, &in_reply_to) {
            Ok(mut s) => {
                if let Some(f) = self.draft.file.take() {
                    match put_away(&f, "trimise") {
                        Ok(to) => s.push_str(&format!("; ciorna mutata in {}", to)),
                        Err(e) => s.push_str(&format!("; ciorna ramasa: {}", e)),
                    }
                }
                self.say(s, false);
                self.book = read_book();
                self.draft = Draft::new();
                self.view = if self.from_file { View::Read } else { View::List };
                if !self.from_file {
                    let sent = self.status.clone();
                    self.load_list();
                    if !self.error {
                        self.status = format!("{}; {}", sent, self.status);
                    }
                }
            }
            Err(e) => self.say(e, true),
        }
    }

    /// Esc while writing: the first warns, the second keeps the draft as a file and goes back.
    fn give_up(&mut self) {
        if self.draft.untouched() || self.draft.is_empty() {
            // P6-532: nothing written (a new letter holds only the signature; an opened draft stays as it was).
            self.view = self.before;
            if let Some(f) = self.draft.file.take() {
                self.say(format!("ciorna a ramas cum era: {}", f), false);
            }
            return;
        }
        let dir = format!("{}/email/ciorne", root());
        if !self.draft.esc_once {
            self.draft.esc_once = true;
            self.say(format!("Esc inca o data: renunti; ciorna ramane in {}", dir), false);
            return;
        }
        let d = &self.draft;
        let text = format!(
            "Catre: {}\nSubiect: {}\nAtasamente: {}\n{}{}{}\n{}\n",
            one_line(&d.fields[0].iter().collect::<String>()),
            one_line(&d.fields[1].iter().collect::<String>()),
            one_line(&d.fields[2].iter().collect::<String>()),
            // P6-532: the account it goes from; the main one has no line.
            if self.account.is_empty() { String::new() } else { format!("Cont: {}\n", self.account) },
            // P6-TUF-107: an answer stays an answer when the draft is written again.
            if d.in_reply_to.is_empty() { String::new() } else { format!("Raspuns la: {}\n", one_line(&d.in_reply_to)) },
            // P6-526: a forwarded letter's attachments are not in the draft file; it says so (P6-532: each time).
            match (d.carried.is_empty(), d.lost.is_empty()) {
                (true, true) => String::new(),
                (true, false) => format!("Ramase doar in scrisoarea redirectionata: {}\n", d.lost),
                (false, _) => format!("Ramase doar in scrisoarea redirectionata: {}\n", one_line(&d.carried.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", "))),
            },
            d.text()
        );
        let r = ensure_dir(&format!("{}/email", root())).and_then(|_| ensure_dir(&dir)).and_then(|_| {
            // P6-TUF-107: after the newest one, so that the list (newest first) shows it on top.
            let last = draft_files().iter().filter_map(|(p, _, _)| p.rsplit_once("ciorna-")?.1.strip_suffix(".txt")?.parse::<usize>().ok()).max().unwrap_or(0);
            let name = (last + 1..10000).chain(1..10000).map(|n| format!("{}/ciorna-{:03}.txt", dir, n)).find(|p| cyber_user::stat(p) == cyber_user::E_NOT_FOUND).ok_or("prea multe ciorne")?;
            write_new(&name, text.as_bytes())?;
            let _ = cyber_user::sync(&name);
            Ok(name)
        });
        match r {
            Ok(name) => {
                let mut said = format!("ciorna pastrata in {}", name);
                if let Some(old) = self.draft.file.take() {
                    match put_away(&old, "vechi") {
                        Ok(to) => said.push_str(&format!("; cea veche in {}", to)),
                        Err(e) => said.push_str(&format!("; cea veche ramasa: {}", e)),
                    }
                }
                self.say(said, false);
                self.draft = Draft::new();
                self.view = self.before;
            }
            Err(e) => self.say(e, true),
        }
    }

    /// The buttons of the bar of each view: (label, the Ctrl letter it stands for; 'b' = back).
    fn buttons(&self) -> &'static [(&'static str, char)] {
        match self.view {
            View::List => &[("Dosare", 'd'), ("Cauta", 'f'), ("Scrie", 'n'), ("Reincarca", 'l'), ("Sterge", TRASH), ("Muta", 'm')],
            View::Folders | View::Drafts => &[("Inapoi", 'b')],
            View::Read => &[("Inapoi", 'b'), ("Raspunde", 'r'), ("Atasamente", 's'), ("Salveaza", 'e'), ("Sterge", TRASH), ("Muta", 'm')],
            View::Write => &[("Renunta", 'b'), ("Trimite", 't')],
        }
    }

    /// The x where each button starts, from the right edge.
    fn button_xs(&self) -> Vec<(usize, usize, &'static str, char)> {
        let mut x = W - 8;
        let mut out = Vec::new();
        for &(label, k) in self.buttons().iter().rev() {
            let w = label.chars().count() * CHAR_W + 16;
            x -= w;
            out.push((x, w, label, k));
            x -= 8;
        }
        out
    }

    /// Returns false when the window should close.
    fn ctrl(&mut self, k: char) -> bool {
        if self.view == View::Write && k != 'b' {
            self.draft.esc_once = false;
        }
        match (self.view, k) {
            // While the search is being typed, its text is what the keys are about.
            (View::List, TRASH | 'm' | 'u' | 'i' | 't' | 'a') if self.typing.is_some() => {}
            (_, 'n') => self.write_new_draft(),
            (View::List, 'l') => self.load_list(),
            (View::List, 'd') => self.load_folders(),
            (View::List, 'k') => self.next_account(),
            (View::List, 'o') => self.load_drafts(),
            (View::Drafts, 'b') => self.view = View::List,
            (View::List, 'f') => self.typing = Some(self.query.chars().collect()),
            (View::List, 't') => self.next_filter(),
            (View::List, 'a') => self.choose_all(),
            (View::Folders, 'b') => self.leave_folders(),
            (View::List | View::Read, TRASH) => self.move_to(None),
            (View::List | View::Read, 'm') => self.start_move(),
            (View::List | View::Read, 'u') => self.toggle_seen(),
            (View::List | View::Read, 'i') => self.toggle_flagged(),
            (View::Read, 'r') => self.answer(false),
            (View::Read, 'a') => self.answer(true),
            (View::Read, 'g') => self.forward(),
            (View::Read, 's') => self.save_attachments(),
            (View::Read, 'e') => self.save_message(),
            (View::Read, 'b') => {
                if self.from_file {
                    return false;
                }
                self.view = View::List;
            }
            (View::Write, 't') => self.send(),
            (View::Write, 'b') => self.give_up(),
            _ => {}
        }
        true
    }

    /// Returns false when the window should close.
    fn key(&mut self, k: char) -> bool {
        match self.view {
            View::List if self.typing.is_some() => {
                let t = self.typing.as_mut().unwrap_or_else(|| unreachable!());
                match k {
                    '\u{1b}' => self.typing = None,
                    '\n' => {
                        self.query = t.iter().collect::<String>().trim().to_string();
                        self.typing = None;
                        self.load_other();
                    }
                    '\u{8}' => {
                        t.pop();
                    }
                    c if !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c) && t.len() < 200 => t.push(c),
                    _ => {}
                }
            }
            // P6-TUF-111: Esc first lets the choice go.
            View::List if k == '\u{1b}' && !self.chosen.is_empty() => {
                self.chosen.clear();
                self.say_chosen();
            }
            View::List if k == '\u{1b}' && !self.query.is_empty() => {
                self.query.clear();
                self.load_other();
            }
            // P6-TUF-110: Esc first goes back to the whole list, then closes the window.
            View::List if k == '\u{1b}' && self.filter != mail::Filter::All => {
                self.filter = mail::Filter::All;
                self.load_other();
            }
            View::Drafts => match k {
                '\u{1b}' => self.view = View::List,
                KEY_UP if self.fsel > 0 => self.fsel -= 1,
                KEY_DOWN if self.fsel + 1 < self.drafts.len() => self.fsel += 1,
                KEY_HOME => self.fsel = 0,
                KEY_END => self.fsel = self.drafts.len().saturating_sub(1),
                '\n' => self.open_draft(),
                _ => {}
            },
            View::Folders => match k {
                '\u{1b}' => self.leave_folders(),
                KEY_UP if self.fsel > 0 => self.fsel -= 1,
                KEY_DOWN if self.fsel + 1 < self.folders.len() => self.fsel += 1,
                KEY_HOME => self.fsel = 0,
                KEY_END => self.fsel = self.folders.len().saturating_sub(1),
                '\n' => self.open_folder(),
                _ => {}
            },
            View::List | View::Read if k == KEY_DELETE => self.move_to(None),
            View::List => match k {
                '\u{1b}' => return false,
                KEY_UP if self.sel > 0 => self.sel -= 1,
                KEY_DOWN if self.sel + 1 < self.list.len() => self.sel += 1,
                KEY_HOME => self.sel = 0,
                KEY_END => self.sel = self.list.len().saturating_sub(1),
                '\n' => self.open_selected(),
                ' ' => self.choose(),
                _ => {}
            },
            View::Read => {
                let last = self.lines.len().saturating_sub(TEXT_ROWS);
                match k {
                    '\u{1b}' | '\u{8}' => return self.ctrl('b'),
                    KEY_UP => self.scroll = self.scroll.saturating_sub(1),
                    KEY_DOWN => self.scroll = (self.scroll + 1).min(last),
                    ' ' => self.scroll = (self.scroll + TEXT_ROWS - 1).min(last),
                    KEY_HOME => self.scroll = 0,
                    KEY_END => self.scroll = last,
                    // P6-TUF-113: 1..9 open that attachment in its program.
                    '1'..='9' => self.open_attachment(k as usize - '1' as usize),
                    _ => {}
                }
            }
            View::Write => {
                let files = self.files();
                if !files.is_empty() {
                    let chosen = self.file_chosen(&files);
                    let d = &mut self.draft;
                    match (k, chosen) {
                        ('\u{1b}', _) => d.hidden = true,
                        (KEY_DOWN, None) => (d.pick, d.moved) = (0, true),
                        (KEY_DOWN, Some(p)) => (d.pick, d.moved) = ((p + 1).min(files.len() - 1), true),
                        // Up from the first row lets the list go (Enter / Tab then leave the field, as before).
                        (KEY_UP, Some(0)) => (d.pick, d.moved) = (0, false),
                        (KEY_UP, Some(p)) => (d.pick, d.moved) = (p - 1, true),
                        ('\t' | '\n', Some(p)) => {
                            let (name, folder) = files[p].clone();
                            self.take_file(&name, folder);
                        }
                        _ => {
                            self.draft.esc_once = false;
                            self.edit(k);
                        }
                    }
                    return true;
                }
                let found = self.suggestions();
                if !found.is_empty() {
                    let chosen = self.chosen(found.len());
                    let d = &mut self.draft;
                    match (k, chosen) {
                        ('\u{1b}', _) => d.hidden = true,
                        (KEY_DOWN | KEY_UP, None) => (d.pick, d.moved) = (0, true),
                        (KEY_DOWN, Some(p)) => (d.pick, d.moved) = ((p + 1).min(found.len() - 1), true),
                        (KEY_UP, Some(p)) => (d.pick, d.moved) = (p.saturating_sub(1), true),
                        ('\t' | '\n', Some(p)) => self.take_suggestion(&found[p]),
                        _ => {
                            self.draft.esc_once = false;
                            self.edit(k);
                        }
                    }
                    return true;
                }
                if k == '\u{1b}' {
                    self.give_up();
                } else {
                    self.draft.esc_once = false;
                    self.edit(k);
                }
            }
        }
        true
    }

    fn edit(&mut self, k: char) {
        let d = &mut self.draft;
        if k == '\t' {
            d.focus = (d.focus + 1) % 4;
            (d.pick, d.hidden, d.moved) = (0, false, false);
            return;
        }
        if d.focus < 3 {
            let f = &mut d.fields[d.focus];
            match k {
                '\n' | KEY_DOWN => {
                    d.focus += 1;
                    (d.pick, d.hidden, d.moved) = (0, false, false);
                }
                KEY_UP if d.focus > 0 => {
                    d.focus -= 1;
                    (d.pick, d.hidden, d.moved) = (0, false, false);
                }
                '\u{8}' => {
                    f.pop();
                    (d.pick, d.hidden, d.moved) = (0, false, false);
                }
                c if !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c) && f.len() < 1000 => {
                    f.push(c);
                    (d.pick, d.hidden, d.moved) = (0, false, false);
                }
                _ => {}
            }
            return;
        }
        let len = d.lines[d.row].len();
        match k {
            '\n' => {
                let rest = d.lines[d.row].split_off(d.col);
                d.row += 1;
                d.lines.insert(d.row, rest);
                d.col = 0;
            }
            '\u{8}' => {
                if d.col > 0 {
                    d.col -= 1;
                    d.lines[d.row].remove(d.col);
                } else if d.row > 0 {
                    let cur = d.lines.remove(d.row);
                    d.row -= 1;
                    d.col = d.lines[d.row].len();
                    d.lines[d.row].extend(cur);
                }
            }
            KEY_DELETE => {
                if d.col < len {
                    d.lines[d.row].remove(d.col);
                } else if d.row + 1 < d.lines.len() {
                    let next = d.lines.remove(d.row + 1);
                    d.lines[d.row].extend(next);
                }
            }
            KEY_LEFT => {
                if d.col > 0 {
                    d.col -= 1;
                } else if d.row > 0 {
                    d.row -= 1;
                    d.col = d.lines[d.row].len();
                }
            }
            KEY_RIGHT => {
                if d.col < len {
                    d.col += 1;
                } else if d.row + 1 < d.lines.len() {
                    d.row += 1;
                    d.col = 0;
                }
            }
            KEY_UP => {
                if d.row > 0 {
                    d.row -= 1;
                    d.col = d.col.min(d.lines[d.row].len());
                } else {
                    d.focus = 2;
                }
            }
            KEY_DOWN if d.row + 1 < d.lines.len() => {
                d.row += 1;
                d.col = d.col.min(d.lines[d.row].len());
            }
            KEY_HOME => d.col = 0,
            KEY_END => d.col = len,
            c if !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c) && len < 1000 && d.lines.len() < 5000 => {
                d.lines[d.row].insert(d.col, c);
                d.col += 1;
            }
            _ => {}
        }
    }

    /// Returns false when the window should close.
    /// The row of the address book's list at this point.
    fn book_row(&self, x: usize, y: usize) -> Option<usize> {
        let n = self.suggestions().len();
        let inside = (LABEL_W..W - 12).contains(&x) && (BOOK_Y..BOOK_Y + n * BOOK_ROW_H + 4).contains(&y);
        (n > 0 && inside).then(|| (y.saturating_sub(BOOK_Y + 2) / BOOK_ROW_H).min(n - 1))
    }

    /// P6-TUF-112: the row of the files' list at this point (row 0 is the folder's name).
    fn file_row(&self, x: usize, y: usize) -> Option<usize> {
        let found = self.files();
        let rows = found.len().min(FILE_ROWS);
        let inside = (LABEL_W..W - 12).contains(&x) && (FILES_Y + 2 + BOOK_ROW_H..FILES_Y + 2 + (rows + 1) * BOOK_ROW_H).contains(&y);
        (rows > 0 && inside).then(|| self.files_top(&found) + (y - FILES_Y - 2 - BOOK_ROW_H) / BOOK_ROW_H)
    }

    /// The first of the files' rows shown: the chosen one stays in sight.
    fn files_top(&self, found: &[(String, bool)]) -> usize {
        let p = self.file_chosen(found).unwrap_or(0);
        p.saturating_sub(FILE_ROWS - 1).min(found.len().saturating_sub(FILE_ROWS))
    }

    fn click(&mut self, x: usize, y: usize) -> bool {
        if y < TOP {
            if let Some(&(_, _, _, k)) = self.button_xs().iter().find(|(bx, w, _, _)| (*bx..bx + w).contains(&x)) {
                return self.ctrl(k);
            }
            return true;
        }
        match self.view {
            View::Folders if y < BAR_Y => {
                let i = self.ftop + (y - TOP) / FOLDER_H;
                if i < self.folders.len().min(self.ftop + FOLDER_ROWS) {
                    self.fsel = i;
                    self.open_folder();
                }
            }
            View::Drafts if y < BAR_Y => {
                let i = self.ftop + (y - TOP) / FOLDER_H;
                if i < self.drafts.len().min(self.ftop + FOLDER_ROWS) {
                    self.fsel = i;
                    self.open_draft();
                }
            }
            View::List if y < BAR_Y && y >= self.list_top() => {
                let i = self.top + (y - self.list_top()) / ROW_H;
                if i < self.list.len() {
                    self.sel = i;
                    self.open_selected();
                }
            }
            // P6-TUF-114: a click on an attachment's line opens it, like its digit key (also past the ninth).
            // P6-544: only a line that is drawn; the strip under the last one is part of none.
            View::Read if (TOP + 8..TOP + 8 + TEXT_ROWS * LINE_H).contains(&y) => {
                let line = self.scroll + (y - TOP - 8) / LINE_H;
                let n = self.msg.as_ref().map_or(0, |m| m.attachments.len());
                if (self.att_first..self.att_first + n).contains(&line) {
                    self.open_attachment(line - self.att_first);
                }
            }
            View::Write if self.file_row(x, y).is_some() => {
                if let Some((name, folder)) = self.file_row(x, y).and_then(|i| self.files().get(i).cloned()) {
                    self.take_file(&name, folder);
                }
            }
            // P6-531: the address book's list lies over the fields and the text; a click there is for it.
            View::Write if self.book_row(x, y).is_some() => {
                if let Some(e) = self.book_row(x, y).and_then(|i| self.suggestions().get(i).cloned()) {
                    self.take_suggestion(&e);
                }
            }
            View::Write if y < ED_Y => {
                let f = (y - TOP - 10) / FIELD_H;
                if f < 3 && f != self.draft.focus {
                    let d = &mut self.draft;
                    (d.focus, d.pick, d.hidden, d.moved) = (f, 0, false, false);
                }
            }
            View::Write if y < BAR_Y => {
                let d = &mut self.draft;
                d.focus = 3;
                let row = d.top + (y - ED_Y) / LINE_H;
                if row < d.lines.len() {
                    d.row = row;
                    d.col = (x.saturating_sub(12) / CHAR_W).min(d.lines[row].len());
                }
            }
            _ => {}
        }
        true
    }

    fn draw(&mut self) {
        let buttons = self.button_xs();
        let c = &mut self.c;
        c.fill(0, 0, W, H, BG);
        c.fill(0, 0, W, TOP, HEAD_BG);
        let title = match self.view {
            View::List => match &self.conf {
                // P6-TUF-105: another account says its name first (two accounts may share an address).
                Ok(conf) if !conf.account.is_empty() => cut(&format!("[{}] {}  {}", conf.account, conf.folder, if conf.me.is_empty() { &conf.user } else { &conf.me }), 38),
                Ok(conf) => cut(&format!("{}  {}", conf.folder, if conf.me.is_empty() { &conf.user } else { &conf.me }), 38),
                Err(_) if !self.account.is_empty() => format!("[{}]", self.account),
                Err(_) => "E-mail".to_string(),
            },
            View::Folders if self.moving.is_some() => "Muta in...".to_string(),
            View::Folders => "Dosarele".to_string(),
            View::Drafts => "Ciornele".to_string(),
            View::Read => cut(self.msg.as_ref().map_or("", |m| &m.subject), 40),
            View::Write if self.draft.file.is_some() => "Ciorna".to_string(),
            View::Write => "Scrisoare noua".to_string(),
        };
        // As many letters as fit before the first button.
        let room = buttons.iter().map(|b| b.0).min().unwrap_or(W).saturating_sub(24) / CHAR_W;
        // P6-536: the open message shows its star too, before the subject.
        let starred = self.view == View::Read && self.list.iter().any(|s| s.number == self.number && s.flagged);
        if starred {
            star(c, 18, TOP / 2);
        }
        let (x, room) = if starred { (32, room.saturating_sub(2)) } else { (12, room) };
        c.text(x, 10, &cut(&title, room.max(8)), HEAD_TEXT, 2);
        for &(bx, w, label, _) in &buttons {
            c.fill(bx, 7, w, TOP - 14, BUTTON);
            c.text(bx + 8, 10, label, HEAD_TEXT, 2);
        }
        match self.view {
            View::List => self.draw_list(),
            View::Folders => self.draw_folders(),
            View::Drafts => self.draw_drafts(),
            View::Read => self.draw_message(),
            View::Write => self.draw_write(),
        }
        let files_shown = !self.files().is_empty();
        let c = &mut self.c;
        c.fill(0, BAR_Y, W, H - BAR_Y, BAR);
        let help = match self.view {
            View::List if self.typing.is_some() => "Scrie ce cauti, apoi Enter  (Esc renunta)",
            View::List if !self.chosen.is_empty() => "Spatiu alege  Ctrl+A toate  Del cos  Ctrl+M muta  Ctrl+U citite / necitite  Ctrl+I stea  Esc renunta la alegere",
            View::List if !self.query.is_empty() => "Enter deschide  Ctrl+F alta cautare  Ctrl+T arata  Esc toata lista  Ctrl+D dosare",
            View::List if self.filter != mail::Filter::All => "Enter deschide  Ctrl+T arata altele  Esc toata lista  Ctrl+F cauta  Ctrl+U citita  Ctrl+I stea  Del cos  Ctrl+M muta",
            View::List => "Enter deschide  Spatiu alege  Ctrl+F cauta  Ctrl+T arata  Ctrl+D dosare  Ctrl+K cont  Ctrl+O ciorne  Del cos  Ctrl+M muta  Ctrl+U citita  Ctrl+I stea",
            View::Folders if matches!(self.moving, Some((0, _, _))) => "Sus/Jos  Enter muta aici scrisorile alese  Esc renunta",
            View::Folders if self.moving.is_some() => "Sus/Jos  Enter muta scrisoarea aici  Esc renunta",
            View::Folders => "Sus/Jos  Enter deschide dosarul  Esc inapoi",
            View::Drafts => "Sus/Jos  Enter scrie ciorna mai departe  Esc inapoi",
            View::Read => "1-9 deschide  Ctrl+R raspunde  Ctrl+A tuturor  Ctrl+G redirectioneaza  Ctrl+S salveaza  Ctrl+E .eml  Del cos  Ctrl+M muta  Ctrl+U citita  Ctrl+I stea  Esc",
            View::Write if files_shown => "Jos/Sus alege  Enter ia fisierul sau deschide dosarul  .. dosarul de sus  Esc ascunde lista  Tab camp  Ctrl+T trimite",
            View::Write => "Tab camp  Ctrl+T trimite  Esc renunta (ciorna ramane)  La Catre: Jos / Tab din agenda",
        };
        c.text(8, BAR_Y + 3, help, SOFT, 1);
        let status: String = self.status.chars().take(150).collect();
        c.text(8, BAR_Y + 14, &status, if self.error { ERROR } else { TEXT }, 1);
        self.win.present_all(&self.c);
    }

    /// Where the rows of the list start: under the search / filter line when there is one.
    fn list_top(&self) -> usize {
        if self.typing.is_some() || !self.query.is_empty() || self.filter != mail::Filter::All { TOP + SEARCH_H } else { TOP }
    }

    fn draw_folders(&mut self) {
        if self.fsel < self.ftop {
            self.ftop = self.fsel;
        }
        if self.fsel >= self.ftop + FOLDER_ROWS {
            self.ftop = self.fsel + 1 - FOLDER_ROWS;
        }
        let c = &mut self.c;
        for (i, f) in self.folders.iter().enumerate().skip(self.ftop).take(FOLDER_ROWS) {
            let y = TOP + (i - self.ftop) * FOLDER_H;
            if i == self.fsel {
                c.fill(0, y, W, FOLDER_H - 1, SEL);
            }
            let w = c.text(12, y + 12, &cut(&f.name, 60), TEXT, 2);
            let k = folder_kind(&f.flags);
            if !k.is_empty() {
                c.text(12 + w + 16, y + 17, &format!("({})", k), SOFT, 1);
            }
            c.fill(0, y + FOLDER_H - 1, W, 1, LINE);
        }
    }

    fn draw_drafts(&mut self) {
        if self.fsel < self.ftop {
            self.ftop = self.fsel;
        }
        if self.fsel >= self.ftop + FOLDER_ROWS {
            self.ftop = self.fsel + 1 - FOLDER_ROWS;
        }
        let c = &mut self.c;
        for (i, (path, to, subject)) in self.drafts.iter().enumerate().skip(self.ftop).take(FOLDER_ROWS) {
            let y = TOP + (i - self.ftop) * FOLDER_H;
            if i == self.fsel {
                c.fill(0, y, W, FOLDER_H - 1, SEL);
            }
            let who = if to.trim().is_empty() { "(fara destinatar)" } else { to.as_str() };
            c.text(12, y + 4, &cut(who, 60), TEXT, 2);
            let name = path.rsplit('/').next().unwrap_or(path);
            let subject = if subject.trim().is_empty() { "(fara subiect)" } else { subject.as_str() };
            c.text(12, y + 27, &cut(&format!("{}   {}", subject, name), 140), SOFT, 1);
            c.fill(0, y + FOLDER_H - 1, W, 1, LINE);
        }
    }

    fn draw_list(&mut self) {
        let top_y = self.list_top();
        let rows = (BAR_Y - top_y) / ROW_H;
        if self.sel < self.top {
            self.top = self.sel;
        }
        if self.sel >= self.top + rows {
            self.top = self.sel + 1 - rows;
        }
        let c = &mut self.c;
        if top_y > TOP {
            c.fill(0, TOP, W, SEARCH_H, BAR);
            // P6-TUF-110: the filter on the right of the line ("doar necitite", "doar cu stea").
            let only = match self.filter {
                mail::Filter::All => "",
                mail::Filter::Unread => "doar necitite",
                mail::Filter::Starred => "doar cu stea",
            };
            let searching = self.typing.is_some() || !self.query.is_empty();
            let ow = only.chars().count() * CHAR_W;
            if searching && !only.is_empty() {
                c.text(W - 12 - ow, TOP + 8, only, BUTTON, 2);
            }
            if searching {
                let w = c.text(12, TOP + 8, "Cauta:", SOFT, 2);
                let shown: String = match &self.typing {
                    Some(t) => t.iter().collect(),
                    None => self.query.clone(),
                };
                let room = (W - 24 - w - 12 - ow - 24) / CHAR_W;
                let w2 = c.text(12 + w + 12, TOP + 8, &cut(&shown, room.min(60)), TEXT, 2);
                if self.typing.is_some() {
                    c.fill(12 + w + 12 + w2, TOP + 6, 2, 20, CURSOR);
                }
            } else {
                let w = c.text(12, TOP + 8, "Arata:", SOFT, 2);
                c.text(12 + w + 12, TOP + 8, only, BUTTON, 2);
            }
        }
        if self.list.is_empty() {
            let msg = match &self.conf {
                Err(_) if !self.account.is_empty() => "Contul nu se poate folosi (motivul e jos). Ctrl+K trece la urmatorul.",
                Err(_) => "Nu am gasit contul: puneti /usb/email.conf si /usb/email.parola (ajutor email).",
                Ok(_) if self.error => "Lista nu s-a incarcat (motivul e jos). Ctrl+L incearca din nou.",
                Ok(_) if !self.query.is_empty() => "Nicio scrisoare cu acest text.",
                Ok(_) if self.filter == mail::Filter::Unread => "Nicio scrisoare necitita. Esc arata toata lista.",
                Ok(_) if self.filter == mail::Filter::Starred => "Nicio scrisoare cu stea (Ctrl+I pune steaua). Esc arata toata lista.",
                Ok(_) => "Nicio scrisoare.",
            };
            c.text(12, top_y + 20, msg, SOFT, 1);
            return;
        }
        for (i, s) in self.list.iter().enumerate().skip(self.top).take(rows) {
            let y = top_y + (i - self.top) * ROW_H;
            let chosen = self.chosen.contains(&s.uid);
            if i == self.sel {
                c.fill(0, y, W, ROW_H - 1, SEL);
            } else if chosen {
                c.fill(0, y, W, ROW_H - 1, CHOSEN);
            }
            if chosen {
                c.fill(0, y, 3, ROW_H - 1, CHOSEN_BAR);
            }
            let right = format!("{}  {}", short_date(&s.date), size_text(s.size));
            let rw = right.chars().count() * 6;
            c.text(W - 12 - rw, y + 8, &right, SOFT, 1);
            if s.flagged {
                // P6-TUF-109: a yellow star under the date (the font has none: drawn from bars).
                star(c, W - 22, y + 30);
            }
            if s.attached {
                // P6-TUF-115: the paperclip, left of the star's place.
                clip(c, W - 40, y + 30);
            }
            let from = cut(if s.from.is_empty() { "(fara expeditor)" } else { &s.from }, (W - 36 - rw) / CHAR_W);
            let subject = cut(if s.subject.is_empty() { "(fara subiect)" } else { &s.subject }, if s.attached { COLS - 3 } else if s.flagged { COLS - 2 } else { COLS }); // P6-536: not under the star (nor the clip)
            if s.seen {
                c.text(12, y + 4, &from, TEXT, 2);
                c.text(12, y + 26, &subject, SOFT, 2);
            } else {
                // P6-TUF-103: not read yet = a dot on the left, the sender and the subject in bold (drawn twice,
                // one pixel apart: the font has no bold of its own).
                c.fill(3, y + 19, 6, 6, BUTTON);
                for dx in [0, 1] {
                    c.text(12 + dx, y + 4, &from, TEXT, 2);
                    c.text(12 + dx, y + 26, &subject, TEXT, 2);
                }
            }
            c.fill(0, y + ROW_H - 1, W, 1, LINE);
        }
    }

    fn draw_message(&mut self) {
        let c = &mut self.c;
        for (i, (l, colour)) in self.lines.iter().enumerate().skip(self.scroll).take(TEXT_ROWS) {
            let y = TOP + 8 + (i - self.scroll) * LINE_H;
            c.text(12, y + 2, l, *colour, 2);
        }
        if self.lines.len() > TEXT_ROWS {
            let h = BAR_Y - TOP - 8;
            let bar = (h * TEXT_ROWS / self.lines.len()).max(12);
            let at = (h - bar) * self.scroll / self.lines.len().saturating_sub(TEXT_ROWS).max(1);
            c.fill(W - 6, TOP + 4 + at, 4, bar, LINE);
        }
    }

    fn draw_write(&mut self) {
        let found = self.suggestions();
        let chosen = self.chosen(found.len());
        let files = self.files();
        let (fchosen, ftop) = (self.file_chosen(&files), self.files_top(&files));
        let dir = self.file_place().0;
        let d = &mut self.draft;
        if d.row < d.top {
            d.top = d.row;
        }
        if d.row >= d.top + ED_ROWS {
            d.top = d.row + 1 - ED_ROWS;
        }
        let c = &mut self.c;
        let fcols = (W - LABEL_W - 24) / CHAR_W;
        for (i, label) in ["Catre:", "Subiect:", "Atasamente:"].iter().enumerate() {
            let y = TOP + 10 + i * FIELD_H;
            c.text(12, y + 6, label, SOFT, 2);
            c.fill(LABEL_W, y, W - LABEL_W - 12, FIELD_H - 4, if d.focus == i { FOCUS } else { LINE });
            c.fill(LABEL_W + 2, y + 2, W - LABEL_W - 16, FIELD_H - 8, FIELD_BG);
            let f = &d.fields[i];
            let skip = f.len().saturating_sub(fcols - 1);
            let shown: String = f.iter().skip(skip).collect();
            if i == 2 && !d.carried.is_empty() {
                // P6-TUF-104: what goes along from the forwarded message, right of the field's own files.
                let names: Vec<&str> = d.carried.iter().map(|(n, _)| n.as_str()).collect();
                let t = format!("+ din scrisoare: {}", names.join(", "));
                c.text(LABEL_W + 8, y + FIELD_H - 3, &cut(&t, (W - LABEL_W - 24) / 6), SOFT, 1);
            } else if i == 2 && !d.lost.is_empty() {
                // P6-532: said as long as the draft is open, so that it does not go without them unnoticed.
                let t = format!("lipsesc, ramase in scrisoarea redirectionata: {}", d.lost);
                c.text(LABEL_W + 8, y + FIELD_H - 3, &cut(&t, (W - LABEL_W - 24) / 6), ERROR, 1);
            } else if shown.is_empty() && i == 2 && d.focus != 2 {
                c.text(LABEL_W + 8, y + 9, "(cai de fisiere, separate prin virgula)", SOFT, 1);
            }
            let w = c.text(LABEL_W + 8, y + 5, &shown, TEXT, 2);
            if d.focus == i {
                c.fill(LABEL_W + 8 + w, y + 4, 2, FIELD_H - 12, CURSOR);
            }
        }
        c.fill(8, ED_Y - 4, W - 16, BAR_Y - ED_Y, if d.focus == 3 { FOCUS } else { LINE });
        c.fill(10, ED_Y - 2, W - 20, BAR_Y - ED_Y - 4, FIELD_BG);
        let cols = (W - 28) / CHAR_W;
        let left = d.col.saturating_sub(cols - 1);
        for (i, line) in d.lines.iter().enumerate().skip(d.top).take(ED_ROWS) {
            let y = ED_Y + (i - d.top) * LINE_H;
            let start = if i == d.row { left } else { 0 };
            let shown: String = line.iter().skip(start).take(cols).collect();
            let colour = if line.first() == Some(&'>') { QUOTE } else { TEXT };
            c.text(14, y + 2, &shown, colour, 2);
            if i == d.row && d.focus == 3 {
                c.fill(14 + (d.col - start) * CHAR_W, y, 2, LINE_H - 2, CURSOR);
            }
        }
        // P6-TUF-112: the files under "Atasamente": the folder's name, then its folders and files.
        if !files.is_empty() {
            let (x, y, w, rh) = (LABEL_W, FILES_Y, W - LABEL_W - 12, BOOK_ROW_H);
            let rows = files.len().min(FILE_ROWS);
            c.fill(x, y, w, (rows + 1) * rh + 4, FOCUS);
            c.fill(x + 2, y + 2, w - 4, (rows + 1) * rh, FIELD_BG);
            let more = if files.len() > FILE_ROWS { format!("  ({} nume, Jos pentru restul)", files.len()) } else { String::new() };
            c.fill(x + 2, y + 2, w - 4, rh, BAR);
            c.text(x + 8, y + 8, &cut(&format!("in {}{}", dir, more), (w - 16) / 6), SOFT, 1);
            for (i, (name, folder)) in files.iter().enumerate().skip(ftop).take(FILE_ROWS) {
                let ry = y + 2 + (i - ftop + 1) * rh;
                if fchosen == Some(i) {
                    c.fill(x + 2, ry, w - 4, rh, SEL);
                }
                let size = if *folder { String::new() } else { let n = cyber_user::stat(&join(&dir, name)); if n >= 0 { size_text(n as u64) } else { String::new() } };
                let room = (w - 24) / CHAR_W - size.len() - 1;
                if name == ".." {
                    c.text(x + 8, ry + 4, ".. (dosarul de sus)", SOFT, 2);
                } else if *folder {
                    c.text(x + 8, ry + 4, &cut(&format!("{}/", name), room), BUTTON, 2);
                } else {
                    c.text(x + 8, ry + 4, &cut(name, room), TEXT, 2);
                    c.text(x + w - 12 - size.len() * CHAR_W, ry + 4, &size, SOFT, 2);
                }
            }
        }
        // P6-TUF-106: the address book's people under "Catre", over the fields below it.
        if !found.is_empty() {
            let (x, y, w, rh) = (LABEL_W, BOOK_Y, W - LABEL_W - 12, BOOK_ROW_H);
            c.fill(x, y, w, found.len() * rh + 4, FOCUS);
            c.fill(x + 2, y + 2, w - 4, found.len() * rh, FIELD_BG);
            for (i, e) in found.iter().enumerate() {
                let ry = y + 2 + i * rh;
                if chosen == Some(i) {
                    c.fill(x + 2, ry, w - 4, rh, SEL);
                }
                c.text(x + 8, ry + 4, &book_shown(e, (w - 16) / CHAR_W), TEXT, 2);
            }
        }
    }
}

/// The window: the list of the account, or one saved message (`file`).
pub fn run(file: Option<&str>) -> i64 {
    open(file, None)
}

/// P6-528: the window on another account (`email-<nume>.conf`).
pub fn run_account(name: &str) -> i64 {
    open(None, Some(name))
}

fn open(file: Option<&str>, account: Option<&str>) -> i64 {
    let win = match Window::open("E-mail", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("email: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS, kept by the app for the whole run.
    let c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut app = App {
        conf: config_named(account),
        account: account.unwrap_or("").to_string(),
        view: View::List,
        before: View::List,
        list: Vec::new(),
        total: 0,
        typing: None,
        query: String::new(),
        filter: mail::Filter::All,
        chosen: Vec::new(),
        validity: 0,
        folders: Vec::new(),
        moving: None,
        fsel: 0,
        ftop: 0,
        sel: 0,
        top: 0,
        number: 0,
        raw: Vec::new(),
        msg: None,
        lines: Vec::new(),
        att_first: 0,
        scroll: 0,
        from_file: file.is_some(),
        draft: Draft::new(),
        drafts: Vec::new(),
        book: read_book(),
        status: String::new(),
        error: false,
        win,
        c,
    };
    match file {
        Some(path) => match read_file(path, mail::MAX_MESSAGE) {
            Ok(raw) => {
                app.show(raw);
                let subject = app.msg.as_ref().map(|m| m.subject.clone()).unwrap_or_default();
                app.say(format!("{}: {}", path, subject), false);
            }
            Err(e) => {
                println!("email: {}", e);
                return 1;
            }
        },
        None => {
            if let (Some(a), Ok(c)) = (account, &app.conf) {
                println!("email: fereastra: contul {} ({})", a, c.user);
            }
            app.load_list()
        }
    }
    app.draw();
    let mut waiting: Option<Event> = None;
    loop {
        let event = waiting.take().or_else(|| app.win.wait_event());
        let trashing = matches!(event, Some(Event::Key(KEY_DELETE))) && matches!(app.view, View::List | View::Read) && app.typing.is_none();
        let once = match event {
            Some(Event::Ctrl(k @ ('u' | 'i' | 'k' | 't' | 'a'))) => Some(k),
            _ => None,
        };
        // P6-540: Enter that takes a file or opens a folder; held, it would go on to the text and add empty lines there.
        let taking = matches!(event, Some(Event::Key('\n'))) && app.file_chosen(&app.files()).is_some();
        // P6-541: 1..9 in a letter start a program; held, they would start it many times before its window shows.
        let opening = match event {
            Some(Event::Key(k @ '1'..='9')) if app.view == View::Read => Some(k),
            _ => None,
        };
        // P6-544: a double click is one click. Its second half would act on what the first one brought under the mouse: an
        // attachment of the letter just opened, or the next letter after the Delete button.
        let clicked = match event {
            Some(Event::Click { x, y, buttons }) if buttons & 1 != 0 => Some((x, y)),
            _ => None,
        };
        let spaced = (matches!(event, Some(Event::Key(' '))) && app.view == View::List && app.typing.is_none()).then_some(app.sel);
        let go_on = match event {
            None => break,
            Some(Event::Key(k)) => app.key(k),
            Some(Event::Ctrl(k)) => app.ctrl(k),
            Some(Event::Click { x, y, buttons }) if buttons & 1 != 0 => app.click(x, y),
            Some(_) => continue,
        };
        if !go_on {
            break;
        }
        app.draw();
        // Delete held down repeats, and the repeats wait while the server answers: one press moves one message, so they
        // are dropped until the key has been up for 300 ms (P6-520). Ctrl+U the same: held, it would end either way (P6-524);
        // Ctrl+K too: held, it would stop at any account (P6-528); Ctrl+T at any filter (P6-TUF-110), Ctrl+A at any choice
        // (P6-TUF-111). Only the same key: Ctrl+U then Ctrl+I = both (P6-536), Ctrl+T then Ctrl+A too (P6-538). Space held
        // walks down the list choosing; on the last row, where it stays, it would choose and let go in turn (P6-538).
        let at_end = spaced == Some(app.sel);
        while (trashing || once.is_some() || at_end || taking || opening.is_some() || clicked.is_some()) && waiting.is_none() {
            match app.win.wait_event_for(300) {
                Ok(Some(Event::Key(KEY_DELETE))) if trashing => {}
                Ok(Some(Event::Ctrl(k))) if once == Some(k) => {}
                Ok(Some(Event::Key(' '))) if at_end => {}
                Ok(Some(Event::Key('\n'))) if taking => {}
                Ok(Some(Event::Key(k))) if opening == Some(k) => {}
                // Only the same spot: a click elsewhere is another one and is not lost.
                Ok(Some(Event::Click { x, y, .. })) if clicked.is_some_and(|(cx, cy)| x.abs_diff(cx) <= SAME_SPOT && y.abs_diff(cy) <= SAME_SPOT) => {}
                Ok(Some(e)) => waiting = Some(e),
                Ok(None) | Err(()) => break,
            }
        }
    }
    println!("email: fereastra inchisa");
    0
}
