//! The disk space map (P6-TUF-14, coada #12 of the TUF lab = idei #7): where the space of the stick or the disk went.
//! It walks a folder once (every file's size, every folder's total), then shows the current folder's contents,
//! largest first: a strip with a coloured part for each, and one row per item with its bar, size and share.
//! On top: how full the whole volume is (`fs_space`). Enter or a click goes into a folder, Backspace goes up,
//! Up/Down choose, `f` opens the chosen folder in Files, Esc closes. `harta <folder>`; by default the stick, else /disk.
//! Inspiration (ideas only): the disk usage analysers of desktop systems (a ring or tiles per folder).
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_UP, Window};
use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(2 * 1024 * 1024);

const W: usize = 720;
const H: usize = 460;
const VOL_Y: usize = 34;
const STRIP_Y: usize = 74;
const STRIP_H: usize = 34;
const LIST_Y: usize = 122;
const ROW_H: usize = 26;
const ROWS: usize = (H - LIST_Y - 22) / ROW_H;
const BAR_X: usize = 12;
const BAR_W: usize = 180;
/// Entries walked at most (a huge stick stops there; the totals then say "at least").
const MAX_NODES: usize = 40_000;
const MAX_DEPTH: usize = 24;

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const TRACK: u32 = 0x00_DD_E3_EA;
const PICK: u32 = 0x00_C8_DC_F0;
const USED: u32 = 0x00_20_70_C0;
const PALETTE: [u32; 8] = [0x00_2A_7F_D4, 0x00_E0_8A_2E, 0x00_3C_A5_5C, 0x00_C8_4B_4B, 0x00_8E_5C_C8, 0x00_2A_A8_A8, 0x00_B8_A0_30, 0x00_80_80_80];

static mut PIXELS: [u32; W * H] = [0; W * H];

struct Node {
    name: String,
    size: u64,
    dir: bool,
    parent: usize,
    children: Vec<usize>,
    files: u32,
    dirs: u32,
}

struct Map {
    nodes: Vec<Node>,
    root_path: String,
    at: usize,
    pick: usize,
    cut: bool,
    volume: Option<(u64, u64)>,
    status: String,
}

/// "12.3 MiB" and so on.
fn human(b: u64) -> String {
    const UNITS: [&str; 5] = ["octeti", "KiB", "MiB", "GiB", "TiB"];
    if b < 1024 {
        return format!("{} {}", b, UNITS[0]);
    }
    let mut v = b as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    let tenths = (v * 10.0 + 0.5) as u64;
    format!("{}.{} {}", tenths / 10, tenths % 10, UNITS[u])
}

/// The names in `dir`: (name, is a folder).
fn list(dir: &str) -> Vec<(String, bool)> {
    let mut buf = alloc::vec![0u8; 32 * 1024];
    let n = cyber_user::list(dir, &mut buf);
    if n <= 0 {
        return Vec::new();
    }
    String::from_utf8_lossy(&buf[..n as usize])
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| match l.strip_suffix('/') {
            Some(d) => (d.to_string(), true),
            None => (l.to_string(), false),
        })
        .collect()
}

impl Map {
    fn path_of(&self, mut i: usize) -> String {
        let mut parts = Vec::new();
        while i != 0 {
            parts.push(self.nodes[i].name.as_str());
            i = self.nodes[i].parent;
        }
        let mut p = self.root_path.clone();
        for part in parts.iter().rev() {
            p.push('/');
            p.push_str(part);
        }
        p
    }

    /// Walks the folder `i` (its path `path`) and fills in the sizes, depth first.
    fn walk(&mut self, i: usize, path: &str, depth: usize) {
        for (name, dir) in list(path) {
            if self.nodes.len() >= MAX_NODES {
                self.cut = true;
                return;
            }
            let child_path = format!("{}/{}", path.trim_end_matches('/'), name);
            let size = if dir { 0 } else { cyber_user::stat(&child_path).max(0) as u64 };
            let c = self.nodes.len();
            self.nodes.push(Node { name, size, dir, parent: i, children: Vec::new(), files: 0, dirs: 0 });
            self.nodes[i].children.push(c);
            if dir && depth < MAX_DEPTH {
                self.walk(c, &child_path, depth + 1);
            }
            let (s, f, d) = (self.nodes[c].size, self.nodes[c].files, self.nodes[c].dirs);
            let n = &mut self.nodes[i];
            n.size += s;
            if dir {
                n.files += f;
                n.dirs += d + 1;
            } else {
                n.files += 1;
            }
        }
        let mut kids = core::mem::take(&mut self.nodes[i].children);
        kids.sort_by(|&a, &b| self.nodes[b].size.cmp(&self.nodes[a].size).then(self.nodes[a].name.cmp(&self.nodes[b].name)));
        self.nodes[i].children = kids;
    }

    fn scan(root: &str) -> Map {
        let root = if root.len() > 1 { root.trim_end_matches('/') } else { root };
        let mut m = Map {
            nodes: alloc::vec![Node { name: String::new(), size: 0, dir: true, parent: 0, children: Vec::new(), files: 0, dirs: 0 }],
            root_path: root.to_string(),
            at: 0,
            pick: 0,
            cut: false,
            volume: cyber_user::fs_space(root).ok(),
            status: String::new(),
        };
        m.walk(0, root, 0);
        if let Some((total, free)) = m.volume {
            println!("harta: volumul lui {}: {} in total, {} liber ({} octeti liberi)", root, human(total), human(free), free);
        }
        if m.cut {
            println!("harta: oprit la {} intrari; totalurile sunt minime", MAX_NODES);
        }
        m.announce();
        m
    }

    /// The current folder's line on the serial port (and the status line).
    fn announce(&mut self) {
        let n = &self.nodes[self.at];
        let biggest = n.children.first().map(|&c| format!("; cel mai mare: {} ({})", self.nodes[c].name, human(self.nodes[c].size))).unwrap_or_default();
        println!("harta: {}: {} fisiere, {} dosare, {} octeti{}", self.path_of(self.at), n.files, n.dirs, n.size, biggest);
        self.status = "Enter / clic = intra, Backspace = sus, f = in Fisiere, Esc = iesire".to_string();
    }

    fn enter(&mut self, row: usize) {
        let Some(&c) = self.nodes[self.at].children.get(row) else { return };
        if self.nodes[c].dir {
            self.at = c;
            self.pick = 0;
            self.announce();
        } else {
            self.status = format!("{} e un fisier ({})", self.nodes[c].name, human(self.nodes[c].size));
        }
    }

    fn up(&mut self) {
        if self.at != 0 {
            let from = self.at;
            self.at = self.nodes[from].parent;
            self.pick = self.nodes[self.at].children.iter().position(|&c| c == from).unwrap_or(0);
            self.announce();
        }
    }

    fn open_in_files(&mut self) {
        let target = match self.nodes[self.at].children.get(self.pick) {
            Some(&c) if self.nodes[c].dir => self.path_of(c),
            _ => self.path_of(self.at),
        };
        let r = cyber_user::spawn_with("/bin/files", &target);
        self.status = if r < 0 { format!("Files: {}", error_text(r)) } else { format!("deschis in Fisiere: {}", target) };
        println!("harta: {}", self.status);
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        let count = self.nodes[self.at].children.len();
        match k {
            '\u{1b}' => return false,
            '\n' => self.enter(self.pick),
            '\u{8}' => self.up(),
            'f' => self.open_in_files(),
            KEY_UP => self.pick = self.pick.saturating_sub(1),
            KEY_DOWN => self.pick = (self.pick + 1).min(count.saturating_sub(1)),
            _ => {}
        }
        true
    }

    fn first_row(&self) -> usize {
        self.pick.saturating_sub(ROWS - 1)
    }

    fn click(&mut self, x: usize, y: usize) {
        let kids = &self.nodes[self.at].children;
        if (STRIP_Y..STRIP_Y + STRIP_H).contains(&y) {
            // The strip: the part under the click.
            let total = self.nodes[self.at].size.max(1);
            let mut left = BAR_X;
            for (row, &c) in kids.iter().enumerate() {
                let w = ((self.nodes[c].size as u128 * (W - 2 * BAR_X) as u128) / total as u128) as usize;
                if (left..left + w.max(1)).contains(&x) {
                    self.pick = row;
                    self.enter(row);
                    return;
                }
                left += w;
            }
        } else if y >= LIST_Y {
            let row = self.first_row() + (y - LIST_Y) / ROW_H;
            if row < kids.len() {
                self.pick = row;
                self.enter(row);
            }
        } else if y < VOL_Y && x < 80 {
            self.up();
        }
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        let here = &self.nodes[self.at];
        let up = if self.at == 0 { "" } else { "[Sus] " };
        c.text(BAR_X, 8, &format!("{}{}  -  {}{}", up, self.path_of(self.at), if self.cut { "cel putin " } else { "" }, human(here.size)), TEXT, 2);
        // The volume.
        match self.volume {
            Some((total, free)) if total > 0 => {
                let used = total.saturating_sub(free);
                let w = W - 2 * BAR_X;
                c.fill(BAR_X, VOL_Y + 14, w, 10, TRACK);
                c.fill(BAR_X, VOL_Y + 14, ((used as u128 * w as u128) / total as u128) as usize, 10, USED);
                let line = format!("volumul: {} folosit din {} ({}%), liber {}", human(used), human(total), used * 100 / total, human(free));
                c.text(BAR_X, VOL_Y, &line, DIM, 1);
            }
            _ => {
                c.text(BAR_X, VOL_Y, "volumul: in memorie (fara marime fixa)", DIM, 1);
            }
        }
        // The strip: one coloured part per item, in proportion.
        let total = here.size.max(1);
        let mut left = BAR_X;
        c.fill(BAR_X, STRIP_Y, W - 2 * BAR_X, STRIP_H, TRACK);
        for (row, &k) in here.children.iter().enumerate() {
            let w = ((self.nodes[k].size as u128 * (W - 2 * BAR_X) as u128) / total as u128) as usize;
            if w == 0 {
                break; // sorted largest first: the rest are thinner than a pixel
            }
            c.fill(left, STRIP_Y, w, STRIP_H, PALETTE[row.min(PALETTE.len() - 1)]);
            if w > 1 {
                c.fill(left + w - 1, STRIP_Y, 1, STRIP_H, BG);
            }
            left += w;
        }
        // The rows.
        let first = self.first_row();
        for (row, &k) in here.children.iter().enumerate().skip(first).take(ROWS) {
            let n = &self.nodes[k];
            let y = LIST_Y + (row - first) * ROW_H;
            if row == self.pick {
                c.fill(4, y - 3, W - 8, ROW_H - 2, PICK);
            }
            let colour = PALETTE[row.min(PALETTE.len() - 1)];
            c.fill(BAR_X, y + 4, BAR_W, 10, TRACK);
            c.fill(BAR_X, y + 4, ((n.size as u128 * BAR_W as u128) / total as u128) as usize, 10, colour);
            let name = if n.dir { format!("{}/", n.name) } else { n.name.clone() };
            c.text(BAR_X + BAR_W + 12, y, &name, TEXT, 2);
            let right = format!("{}  {}%", human(n.size), n.size * 100 / total);
            c.text(W - 12 - right.len() * 6, y + 6, &right, DIM, 1);
        }
        if here.children.is_empty() {
            c.text(BAR_X, LIST_Y, "dosar gol", DIM, 2);
        }
        c.text(BAR_X, H - 16, &self.status, DIM, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let root = match cyber_user::args().nth(1) {
        Some(p) => p.to_string(),
        None if cyber_user::fs_space("/usb").is_ok() => "/usb".to_string(),
        None => "/disk".to_string(),
    };
    let win = match Window::open("Harta discului", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("harta: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    c.fill(0, 0, W, H, BG);
    c.text(BAR_X, 8, &format!("Masor {} ...", root), TEXT, 2);
    win.present_all(&c);
    let mut m = Map::scan(&root);
    m.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key(k) => {
                if !m.key(k) {
                    break;
                }
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 => m.click(x, y),
            _ => {}
        }
        m.draw(&mut c, &win);
    }
    0
}
