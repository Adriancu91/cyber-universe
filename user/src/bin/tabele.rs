//! Tables (P6-TUF-52, coada #50 of the TUF lab; a base for the office suite): a CSV file shown as a grid, the first
//! line as the header. A click on a column's name sorts by it (again = the other way); numbers sort as numbers
//! ("1 234,5" too), text in Romanian order without minding diacritics. Typing filters the rows (every word must be
//! in the row, with or without diacritics); Esc clears the filter, then closes. Up/Down/Home/End choose the row,
//! Left/Right move the columns; the chosen row is written whole at the bottom. Ctrl+S writes what is shown (filtered
//! and sorted) next to the file, as `<nume>-vedere.csv`, never over a file that exists.
//! Separator `;`, `,` or tab, guessed; UTF-8 or Windows-1250 (user/src/csv.rs).
//!   tabele <fisier.csv>
//! Inspiration (ideas only): the sortable, filterable grids of spreadsheet programs.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../csv.rs"]
mod csv;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_END, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(40 * 1024 * 1024);

const W: usize = 960;
const H: usize = 600;
const BOX_H: usize = 36;
const HEAD_Y: usize = BOX_H + 4;
const HEAD_H: usize = 20;
const ROW_H: usize = 16;
const GRID_Y: usize = HEAD_Y + HEAD_H;
const STATUS_H: usize = 36;
const ROWS: usize = (H - GRID_Y - STATUS_H) / ROW_H;
const NUM_W: usize = 7 * 6;
/// The widest a column gets, in characters.
const COL_MAX: usize = 28;
/// The biggest file read.
const MAX_FILE: usize = 6 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;

const BG: u32 = 0x00_FF_FF_FF;
const BAR: u32 = 0x00_F4_F6_F8;
const HEAD: u32 = 0x00_E2_E7_EC;
const LINE: u32 = 0x00_D8_DE_E4;
const ODD: u32 = 0x00_F7_F9_FB;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BLUE: u32 = 0x00_20_70_C0;
const PICK: u32 = 0x00_C8_DC_F0;

static mut PIXELS: [u32; W * H] = [0; W * H];

struct View {
    path: String,
    table: csv::Table,
    /// Each column: its width in characters and whether every non-empty cell is a number.
    widths: Vec<usize>,
    numeric: Vec<bool>,
    /// The rows shown (indices in `table.rows`), filtered and sorted.
    shown: Vec<usize>,
    query: String,
    sort: Option<(usize, bool)>,
    pick: usize,
    first_col: usize,
    status: String,
}

fn fold(s: &str) -> String {
    s.chars().map(cyber_user::text::fold_char).collect()
}

/// Text in Romanian order, without minding case and diacritics (ties: the exact text).
fn text_order(a: &str, b: &str) -> Ordering {
    fold(a).cmp(&fold(b)).then_with(|| a.cmp(b))
}

/// `s` cut to `n` characters (with "~" when cut).
fn cut(s: &str, n: usize) -> String {
    let one_line: String = s.chars().map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c }).collect();
    if one_line.chars().count() <= n {
        return one_line;
    }
    let mut out: String = one_line.chars().take(n.saturating_sub(1)).collect();
    out.push('~');
    out
}

impl View {
    fn new(path: &str, table: csv::Table) -> View {
        let cols = table.header.len();
        let mut widths: Vec<usize> = table.header.iter().map(|h| h.chars().count() + 2).collect();
        let mut numeric = alloc::vec![true; cols];
        let mut seen = alloc::vec![false; cols];
        for r in table.rows.iter().take(5000) {
            for (i, cell) in r.iter().enumerate() {
                widths[i] = widths[i].max(cell.chars().count());
                if !cell.trim().is_empty() {
                    seen[i] = true;
                    numeric[i] &= csv::number(cell).is_some();
                }
            }
        }
        for i in 0..cols {
            widths[i] = widths[i].clamp(4, COL_MAX);
            numeric[i] &= seen[i];
        }
        let mut v = View {
            path: String::from(path),
            shown: (0..table.rows.len()).collect(),
            table,
            widths,
            numeric,
            query: String::new(),
            sort: None,
            pick: 0,
            first_col: 0,
            status: String::new(),
        };
        v.status = v.hint();
        v
    }

    fn hint(&self) -> String {
        String::from("clic pe nume = sorteaza; scrie = filtreaza; sus/jos/stanga/dreapta; Ctrl+S = salveaza vederea; Esc")
    }

    /// Filters by the query, then sorts.
    fn refresh(&mut self) {
        let q = fold(&self.query);
        let words: Vec<&str> = q.split_whitespace().collect();
        self.shown = (0..self.table.rows.len())
            .filter(|&i| {
                if words.is_empty() {
                    return true;
                }
                let row = fold(&self.table.rows[i].join("\u{1}"));
                words.iter().all(|w| row.contains(w))
            })
            .collect();
        if let Some((col, up)) = self.sort {
            let rows = &self.table.rows;
            let numeric = self.numeric[col];
            self.shown.sort_by(|&a, &b| {
                let (x, y) = (&rows[a][col], &rows[b][col]);
                // Empty cells go last whichever way.
                let o = match (x.trim().is_empty(), y.trim().is_empty()) {
                    (true, true) => return Ordering::Equal,
                    (true, false) => return Ordering::Greater,
                    (false, true) => return Ordering::Less,
                    _ if numeric => {
                        let (p, q) = (csv::number(x).unwrap_or(0.0), csv::number(y).unwrap_or(0.0));
                        p.partial_cmp(&q).unwrap_or(Ordering::Equal)
                    }
                    _ => text_order(x, y),
                };
                if up { o } else { o.reverse() }
            });
        }
        self.pick = self.pick.min(self.shown.len().saturating_sub(1));
    }

    fn sort_by(&mut self, col: usize) {
        let up = !matches!(self.sort, Some((c, true)) if c == col);
        self.sort = Some((col, up));
        self.refresh();
        self.pick = 0;
        let first = self.shown.first().map_or(String::new(), |&r| cut(&self.table.rows[r][col], 40));
        println!("tabele: sortat dupa {} {}{}, primul: {}", self.table.header[col], if up { "crescator" } else { "descrescator" }, if self.numeric[col] { " (numere)" } else { "" }, first);
        self.status = format!("sortat dupa {} {}", self.table.header[col], if up { "crescator" } else { "descrescator" });
    }

    /// The columns that fit, from `first_col`: (column, x, width in pixels).
    fn columns(&self) -> Vec<(usize, usize, usize)> {
        let mut out = Vec::new();
        let mut x = NUM_W + 4;
        for c in self.first_col..self.table.header.len() {
            let w = self.widths[c] * 6 + 10;
            if x >= W {
                break;
            }
            out.push((c, x, w));
            x += w;
        }
        out
    }

    /// Writes the rows shown, in their order, next to the file; returns the path or the reason.
    fn save_view(&self) -> Result<String, String> {
        let stem = self.path.strip_suffix(".csv").or_else(|| self.path.strip_suffix(".CSV")).unwrap_or(&self.path);
        let mut target = format!("{}-vedere.csv", stem);
        let mut n = 2;
        while cyber_user::stat(&target) >= 0 {
            target = format!("{}-vedere-{}.csv", stem, n);
            n += 1;
        }
        let sep = self.table.separator;
        let mut out = String::new();
        csv::line(&self.table.header, sep, &mut out);
        for &r in &self.shown {
            csv::line(&self.table.rows[r], sep, &mut out);
        }
        let r = cyber_user::create(&target, false);
        let fd = if r < 0 { r } else { cyber_user::open(&target) };
        if fd < 0 {
            return Err(format!("nu pot scrie {}: {}", target, error_text(fd)));
        }
        let written = cyber_user::write(fd as u64, out.as_bytes());
        cyber_user::close(fd);
        if written != out.len() as i64 {
            let _ = cyber_user::remove(&target);
            return Err(format!("{}: scriere incompleta", target));
        }
        Ok(target)
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        match k {
            '\u{1b}' if self.query.is_empty() => return false,
            '\u{1b}' => {
                self.query.clear();
                self.refresh();
                self.status = self.hint();
            }
            '\u{8}' => {
                self.query.pop();
                self.refresh();
                self.log_filter();
            }
            KEY_UP => self.pick = self.pick.saturating_sub(1),
            KEY_DOWN => self.pick = (self.pick + 1).min(self.shown.len().saturating_sub(1)),
            KEY_HOME => self.pick = 0,
            KEY_END => self.pick = self.shown.len().saturating_sub(1),
            KEY_LEFT => self.first_col = self.first_col.saturating_sub(1),
            KEY_RIGHT => self.first_col = (self.first_col + 1).min(self.table.header.len().saturating_sub(1)),
            c if cyber_user::text::typed(c) && self.query.chars().count() < 40 => {
                self.query.push(c);
                self.refresh();
                self.log_filter();
            }
            _ => {}
        }
        true
    }

    fn log_filter(&mut self) {
        self.status = format!("{} din {} randuri au \"{}\"", self.shown.len(), self.table.rows.len(), self.query);
        if !self.query.is_empty() {
            println!("tabele: cautare \"{}\": {} randuri", self.query, self.shown.len());
        }
    }

    fn click(&mut self, x: usize, y: usize) {
        if (HEAD_Y..HEAD_Y + HEAD_H).contains(&y) {
            if let Some(&(c, _, _)) = self.columns().iter().find(|(_, cx, w)| (*cx..*cx + *w).contains(&x)) {
                self.sort_by(c);
            }
        } else if (GRID_Y..GRID_Y + ROWS * ROW_H).contains(&y) {
            let i = self.first_row() + (y - GRID_Y) / ROW_H;
            if i < self.shown.len() {
                self.pick = i;
            }
        }
    }

    fn first_row(&self) -> usize {
        self.pick.saturating_sub(ROWS - 1)
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.fill(0, 0, W, BOX_H, BAR);
        c.fill(8, 5, W - 16, BOX_H - 10, BG);
        let label = if self.query.is_empty() { String::from("Filtreaza: _") } else { format!("Filtreaza: {}_", self.query) };
        c.text(16, 10, &label, if self.query.is_empty() { DIM } else { TEXT }, 2);
        let cols = self.columns();
        c.fill(0, HEAD_Y, W, HEAD_H, HEAD);
        c.text(4, HEAD_Y + 6, "#", DIM, 1);
        for &(col, x, w) in &cols {
            let mut name = cut(&self.table.header[col], self.widths[col] - 1);
            if let Some((sc, up)) = self.sort.filter(|(sc, _)| *sc == col) {
                let _ = sc;
                name = format!("{}{}", cut(&self.table.header[col], self.widths[col] - 3), if up { " ^" } else { " v" });
            }
            c.text(x + 4, HEAD_Y + 6, &name, if self.sort.is_some_and(|(s, _)| s == col) { BLUE } else { TEXT }, 1);
            c.fill(x + w - 1, HEAD_Y, 1, HEAD_H + ROWS * ROW_H, LINE);
        }
        let first = self.first_row();
        for (row, &r) in self.shown.iter().enumerate().skip(first).take(ROWS) {
            let y = GRID_Y + (row - first) * ROW_H;
            let colour = if row == self.pick { PICK } else if row % 2 == 1 { ODD } else { BG };
            c.fill(0, y, W, ROW_H, colour);
            c.text(4, y + 4, &format!("{}", r + 1), DIM, 1);
            for &(col, x, w) in &cols {
                let cell = cut(&self.table.rows[r][col], self.widths[col]);
                // Numbers to the right, text to the left.
                let tx = if self.numeric[col] { x + w.saturating_sub(6 + cell.chars().count() * 6) } else { x + 4 };
                c.text(tx, y + 4, &cell, TEXT, 1);
                c.fill(x + w - 1, y, 1, ROW_H, LINE);
            }
        }
        c.fill(0, H - STATUS_H, W, STATUS_H, BAR);
        if let Some(&r) = self.shown.get(self.pick) {
            let mut whole = String::new();
            for (i, cell) in self.table.rows[r].iter().enumerate() {
                if i > 0 {
                    whole.push_str("  |  ");
                }
                whole.push_str(&self.table.header[i]);
                whole.push_str(": ");
                whole.push_str(cell);
            }
            c.text(8, H - STATUS_H + 5, &cut(&whole, (W - 16) / 6), TEXT, 1);
        }
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        let info = format!("{}: {} / {} randuri, {} coloane, {}  |  {}", name, self.shown.len(), self.table.rows.len(), self.table.header.len(), if self.table.cp1250 { "Windows-1250" } else { "UTF-8" }, self.status);
        c.text(8, H - STATUS_H + 21, &cut(&info, (W - 16) / 6), DIM, 1);
        win.present_all(c);
    }
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let mut out = Vec::new();
    let mut buf = alloc::vec![0u8; 64 * 1024];
    loop {
        let n = cyber_user::read(fd, &mut buf);
        if n <= 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
        if out.len() > MAX_FILE {
            cyber_user::close(fd);
            return Err(format!("{} e prea mare (cel mult {} MiB)", path, MAX_FILE >> 20));
        }
    }
    cyber_user::close(fd);
    Ok(out)
}

fn main() -> i64 {
    let Some(path) = cyber_user::args().nth(1) else {
        println!("tabele: tabele <fisier.csv> (sau deschide un .csv din Fisiere)");
        return 1;
    };
    let bytes = match read_file(path) {
        Ok(b) => b,
        Err(e) => {
            println!("tabele: {}", e);
            return 1;
        }
    };
    let table = csv::read(&bytes, MAX_ROWS);
    if table.header.is_empty() {
        println!("tabele: {} e gol", path);
        return 1;
    }
    println!(
        "tabele: deschis {} ({} randuri, {} coloane, separator {}, {})",
        path,
        table.rows.len(),
        table.header.len(),
        match table.separator {
            '\t' => "tab",
            ';' => "punct si virgula",
            _ => "virgula",
        },
        if table.cp1250 { "Windows-1250" } else { "UTF-8" }
    );
    let mut v = View::new(path, table);
    let win = match Window::open("Tabele", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("tabele: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    v.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key(k) => {
                if !v.key(k) {
                    break;
                }
            }
            Event::Ctrl('s') => {
                v.status = match v.save_view() {
                    Ok(p) => format!("vederea salvata in {}", p),
                    Err(e) => e,
                };
                println!("tabele: {}", v.status);
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 => v.click(x, y),
            _ => {}
        }
        v.draw(&mut c, &win);
    }
    0
}
