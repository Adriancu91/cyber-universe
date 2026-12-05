//! Sah (P6-TUF-77, coada #76 of the TUF lab): chess against a weak computer. You play white: click a piece, then its
//! square (the squares it may go to are marked), or type the move ("e2e4", "e7e8q" to choose the promotion) and Enter.
//! The computer answers at once; it looks only 2 half-moves ahead (1 / 2 / 3 change that), so it is easy to beat.
//! Every rule is kept: castling, en passant, promotion, check, mate, stalemate. "Inapoi" (or U) takes back your last
//! move and its answer; "Joc nou" (or N) starts again; Esc closes.
//!   sah                           the window          sah --samanta <n>   the computer chooses the same way (tests)
//!   sah --verifica                counts the legal moves of known positions (perft) and ends (0 = good)
//! Inspiration (ideas only): the rules of chess (public), the perft method of checking a move generator and its
//! published counts, the minimax search with alpha-beta of textbooks. Our own code.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../noroc.rs"]
mod noroc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, Window};
use cyber_user::{error_text, println};
use noroc::Rng;

cyber_user::entry!(main);
cyber_user::heap!(256 * 1024);

const SQ: usize = 56;
const BX: usize = 28;
const BY: usize = 16;
const PANEL_X: usize = BX + 8 * SQ + 20;
const W: usize = PANEL_X + 210;
const H: usize = BY + 8 * SQ + 40;
const NEW_BTN: (usize, usize, usize, usize) = (PANEL_X, H - 120, 180, 34);
const BACK_BTN: (usize, usize, usize, usize) = (PANEL_X, H - 76, 180, 34);

const BG: u32 = 0x00_2A_30_38;
const LIGHT_SQ: u32 = 0x00_EE_DC_B4;
const DARK_SQ: u32 = 0x00_B0_88_62;
const PICKED: u32 = 0x00_6A_A8_E0;
const LAST: u32 = 0x00_D8_C8_60;
const DOT: u32 = 0x00_30_60_A0;
const TEXT: u32 = 0x00_EE_F0_F2;
const DIM: u32 = 0x00_A0_A8_B0;
const BUTTON: u32 = 0x00_20_70_C0;
const WHITE_PIECE: u32 = 0x00_FA_FA_F6;
const BLACK_PIECE: u32 = 0x00_24_24_28;

static mut PIXELS: [u32; W * H] = [0; W * H];

const P: i8 = 1;
const N: i8 = 2;
const B: i8 = 3;
const R: i8 = 4;
const Q: i8 = 5;
const K: i8 = 6;
/// Castling rights.
const WK: u8 = 1;
const WQ: u8 = 2;
const BK: u8 = 4;
const BQ: u8 = 8;

const KNIGHT: [(i8, i8); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];
const KING: [(i8, i8); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
const ROOK_DIRS: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const BISHOP_DIRS: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

/// A position: squares 0..64 = a1, b1, ... h8; a piece is its kind (P..K), positive for white.
#[derive(Clone, Copy)]
struct Pos {
    b: [i8; 64],
    white: bool,
    castle: u8,
    /// The square a pawn may take en passant on, if any.
    ep: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Move {
    from: u8,
    to: u8,
    /// The kind a pawn becomes on the last rank (0 = none).
    promo: i8,
}

fn sq(file: i8, rank: i8) -> Option<u8> {
    ((0..8).contains(&file) && (0..8).contains(&rank)).then(|| (rank * 8 + file) as u8)
}

fn name(s: u8) -> String {
    format!("{}{}", (b'a' + s % 8) as char, s / 8 + 1)
}

fn move_text(m: Move) -> String {
    let promo = match m.promo {
        N => "n",
        B => "b",
        R => "r",
        Q => "q",
        _ => "",
    };
    format!("{}{}{}", name(m.from), name(m.to), promo)
}

impl Pos {
    fn start() -> Pos {
        Pos::fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -").unwrap_or(Pos { b: [0; 64], white: true, castle: 0, ep: None })
    }

    /// The first four fields of a FEN line (placement, side, castling, en passant).
    fn fen(text: &str) -> Option<Pos> {
        let mut f = text.split_whitespace();
        let mut b = [0i8; 64];
        let (mut file, mut rank) = (0i8, 7i8);
        for ch in f.next()?.chars() {
            match ch {
                '/' => {
                    rank -= 1;
                    file = 0;
                }
                '1'..='8' => file += ch as i8 - b'0' as i8,
                _ => {
                    let kind = match ch.to_ascii_lowercase() {
                        'p' => P,
                        'n' => N,
                        'b' => B,
                        'r' => R,
                        'q' => Q,
                        'k' => K,
                        _ => return None,
                    };
                    b[sq(file, rank)? as usize] = if ch.is_ascii_uppercase() { kind } else { -kind };
                    file += 1;
                }
            }
        }
        let white = f.next()? == "w";
        let mut castle = 0;
        for ch in f.next()?.chars() {
            castle |= match ch {
                'K' => WK,
                'Q' => WQ,
                'k' => BK,
                'q' => BQ,
                _ => 0,
            };
        }
        let ep = f.next().and_then(|e| {
            let e = e.as_bytes();
            (e.len() == 2).then(|| sq(e[0] as i8 - b'a' as i8, e[1] as i8 - b'1' as i8)).flatten()
        });
        Some(Pos { b, white, castle, ep })
    }

    fn mine(&self, p: i8) -> bool {
        if self.white { p > 0 } else { p < 0 }
    }

    /// Whether `s` is attacked by the white (`by_white`) or the black pieces.
    fn attacked(&self, s: u8, by_white: bool) -> bool {
        let (f, r) = ((s % 8) as i8, (s / 8) as i8);
        let sign: i8 = if by_white { 1 } else { -1 };
        // A pawn attacks forward: a white pawn on the rank below.
        for df in [-1, 1] {
            if let Some(t) = sq(f + df, r - sign)
                && self.b[t as usize] == P * sign
            {
                return true;
            }
        }
        for (df, dr) in KNIGHT {
            if let Some(t) = sq(f + df, r + dr)
                && self.b[t as usize] == N * sign
            {
                return true;
            }
        }
        for (df, dr) in KING {
            if let Some(t) = sq(f + df, r + dr)
                && self.b[t as usize] == K * sign
            {
                return true;
            }
        }
        for (dirs, a, b) in [(ROOK_DIRS, R, Q), (BISHOP_DIRS, B, Q)] {
            for (df, dr) in dirs {
                let (mut x, mut y) = (f + df, r + dr);
                while let Some(t) = sq(x, y) {
                    let p = self.b[t as usize];
                    if p != 0 {
                        if p == a * sign || p == b * sign {
                            return true;
                        }
                        break;
                    }
                    x += df;
                    y += dr;
                }
            }
        }
        false
    }

    fn king(&self, white: bool) -> Option<u8> {
        let k = if white { K } else { -K };
        self.b.iter().position(|&p| p == k).map(|i| i as u8)
    }

    fn in_check(&self, white: bool) -> bool {
        self.king(white).is_some_and(|k| self.attacked(k, !white))
    }

    /// Every move of the side to move that follows the pieces' paths (the king may still be left in check).
    fn pseudo(&self) -> Vec<Move> {
        let mut out = Vec::with_capacity(48);
        let sign: i8 = if self.white { 1 } else { -1 };
        for s in 0..64u8 {
            let p = self.b[s as usize];
            if p == 0 || !self.mine(p) {
                continue;
            }
            let (f, r) = ((s % 8) as i8, (s / 8) as i8);
            let add = |to: u8, out: &mut Vec<Move>| out.push(Move { from: s, to, promo: 0 });
            match p.abs() {
                P => {
                    let last = if self.white { 7 } else { 0 };
                    let push = |to: u8, out: &mut Vec<Move>| {
                        if (to / 8) as i8 == last {
                            for promo in [Q, R, B, N] {
                                out.push(Move { from: s, to, promo });
                            }
                        } else {
                            out.push(Move { from: s, to, promo: 0 });
                        }
                    };
                    if let Some(t) = sq(f, r + sign)
                        && self.b[t as usize] == 0
                    {
                        push(t, &mut out);
                        let start = if self.white { 1 } else { 6 };
                        if r == start
                            && let Some(t2) = sq(f, r + 2 * sign)
                            && self.b[t2 as usize] == 0
                        {
                            push(t2, &mut out);
                        }
                    }
                    for df in [-1, 1] {
                        if let Some(t) = sq(f + df, r + sign) {
                            let q = self.b[t as usize];
                            if (q != 0 && !self.mine(q)) || self.ep == Some(t) {
                                push(t, &mut out);
                            }
                        }
                    }
                }
                N | K => {
                    let steps = if p.abs() == N { KNIGHT } else { KING };
                    for (df, dr) in steps {
                        if let Some(t) = sq(f + df, r + dr)
                            && !self.mine(self.b[t as usize])
                        {
                            add(t, &mut out);
                        }
                    }
                }
                kind => {
                    let dirs: &[(i8, i8)] = match kind {
                        B => &BISHOP_DIRS,
                        R => &ROOK_DIRS,
                        _ => &[(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)],
                    };
                    for &(df, dr) in dirs {
                        let (mut x, mut y) = (f + df, r + dr);
                        while let Some(t) = sq(x, y) {
                            let q = self.b[t as usize];
                            if self.mine(q) {
                                break;
                            }
                            add(t, &mut out);
                            if q != 0 {
                                break;
                            }
                            x += df;
                            y += dr;
                        }
                    }
                }
            }
        }
        // Castling: the right kept, the squares between empty, the king not in check and not crossing an attack.
        let (rank, ks, qs) = if self.white { (0u8, WK, WQ) } else { (56u8, BK, BQ) };
        let k = rank + 4;
        if self.b[k as usize] == K * sign && !self.attacked(k, !self.white) {
            let empty = |list: &[u8]| list.iter().all(|&s| self.b[(rank + s) as usize] == 0);
            if self.castle & ks != 0 && self.b[(rank + 7) as usize] == R * sign && empty(&[5, 6]) && !self.attacked(rank + 5, !self.white) && !self.attacked(rank + 6, !self.white) {
                out.push(Move { from: k, to: rank + 6, promo: 0 });
            }
            if self.castle & qs != 0 && self.b[rank as usize] == R * sign && empty(&[1, 2, 3]) && !self.attacked(rank + 3, !self.white) && !self.attacked(rank + 2, !self.white) {
                out.push(Move { from: k, to: rank + 2, promo: 0 });
            }
        }
        out
    }

    fn play(&self, m: Move) -> Pos {
        let mut n = *self;
        let p = n.b[m.from as usize];
        let sign: i8 = if p > 0 { 1 } else { -1 };
        n.b[m.to as usize] = p;
        n.b[m.from as usize] = 0;
        if p.abs() == P {
            if self.ep == Some(m.to) {
                n.b[(m.to as i8 - 8 * sign) as usize] = 0;
            }
            if m.to / 8 == 0 || m.to / 8 == 7 {
                n.b[m.to as usize] = sign * if m.promo == 0 { Q } else { m.promo };
            }
        }
        if p.abs() == K && (m.to as i8 - m.from as i8).abs() == 2 {
            let (rook_from, rook_to) = if m.to > m.from { (m.from + 3, m.from + 1) } else { (m.from - 4, m.from - 1) };
            n.b[rook_to as usize] = n.b[rook_from as usize];
            n.b[rook_from as usize] = 0;
        }
        for (s, right) in [(4u8, WK | WQ), (0, WQ), (7, WK), (60, BK | BQ), (56, BQ), (63, BK)] {
            if m.from == s || m.to == s {
                n.castle &= !right;
            }
        }
        n.ep = (p.abs() == P && (m.to as i8 - m.from as i8).abs() == 16).then(|| ((m.from as i8 + m.to as i8) / 2) as u8);
        n.white = !self.white;
        n
    }

    fn legal(&self) -> Vec<Move> {
        self.pseudo().into_iter().filter(|&m| !self.play(m).in_check(self.white)).collect()
    }

    fn perft(&self, depth: u32) -> u64 {
        if depth == 0 {
            return 1;
        }
        let moves = self.legal();
        if depth == 1 {
            return moves.len() as u64;
        }
        moves.iter().map(|&m| self.play(m).perft(depth - 1)).sum()
    }

    /// Only the two kings left.
    fn bare_kings(&self) -> bool {
        self.b.iter().all(|&p| p == 0 || p.abs() == K)
    }
}

// ---- the weak computer: material and a little position, a short alpha-beta search ----

const VALUE: [i32; 7] = [0, 100, 300, 310, 500, 900, 0];
const MATE: i32 = 100_000;

/// The position's score for the side to move.
fn eval(p: &Pos) -> i32 {
    let mut s = 0;
    for (i, &pc) in p.b.iter().enumerate() {
        if pc == 0 {
            continue;
        }
        let (f, r) = ((i % 8) as i32, (i / 8) as i32);
        let centre = 6 - ((2 * f - 7).abs() + (2 * r - 7).abs()) / 2;
        let mut v = VALUE[pc.unsigned_abs() as usize];
        match pc.abs() {
            N | B => v += 4 * centre,
            P => v += 3 * if pc > 0 { r } else { 7 - r } + centre,
            _ => {}
        }
        s += if pc > 0 { v } else { -v };
    }
    if p.white { s } else { -s }
}

fn search(p: &Pos, depth: u32, mut alpha: i32, beta: i32, ply: i32, nodes: &mut u64) -> i32 {
    *nodes += 1;
    let moves = p.legal();
    if moves.is_empty() {
        return if p.in_check(p.white) { -MATE + ply } else { 0 };
    }
    if depth == 0 {
        return eval(p);
    }
    for m in moves {
        let v = -search(&p.play(m), depth - 1, -beta, -alpha, ply + 1, nodes);
        if v >= beta {
            return v;
        }
        alpha = alpha.max(v);
    }
    alpha
}

/// The computer's move: the best after `depth` half-moves; among equal ones, one by chance.
fn choose(p: &Pos, depth: u32, rng: &mut Rng) -> Option<(Move, u64)> {
    let moves = p.legal();
    let mut nodes = 0;
    let mut best: Vec<Move> = Vec::new();
    let mut best_v = -MATE - 1;
    for m in moves {
        let v = -search(&p.play(m), depth - 1, -MATE - 1, MATE + 1, 1, &mut nodes);
        if v > best_v {
            best_v = v;
            best.clear();
        }
        if v == best_v {
            best.push(m);
        }
    }
    (!best.is_empty()).then(|| (best[rng.below(best.len())], nodes))
}

// ---- the window ----

/// The pieces' pictures, 12 x 12 ('#' = the piece), in the order P N B R Q K.
const SHAPES: [[&str; 12]; 6] = [
    ["............", ".....##.....", "....####....", "....####....", ".....##.....", "....####....", ".....##.....", ".....##.....", "....####....", "...######...", "..########..", "............"],
    ["............", ".....##.....", "....####....", "...######...", "..###.####..", ".....#####..", "....#####...", "...#####....", "...######...", "..########..", "..########..", "............"],
    ["............", ".....##.....", "....##.#....", "....#.##....", "....####....", ".....##.....", "....####....", ".....##.....", "....####....", "...######...", "..########..", "............"],
    ["............", "..#.##.##.#.", "..########..", "...######...", "....####....", "....####....", "....####....", "....####....", "...######...", "..########..", "..########..", "............"],
    ["............", ".#..#..#..#.", ".#..#..#..#.", ".##.##.##.#.", "..########..", "..########..", "...######...", "....####....", "...######...", "..########..", "..########..", "............"],
    [".....##.....", "....####....", ".....##.....", "...######...", "..########..", "..########..", "...######...", "....####....", "...######...", "..########..", "..########..", "............"],
];

struct Game {
    pos: Pos,
    /// The positions before each of your moves (for "Inapoi").
    history: Vec<Pos>,
    picked: Option<u8>,
    last: Option<Move>,
    typed: String,
    status: String,
    over: bool,
    depth: u32,
    moves: Vec<String>,
    rng: Rng,
}

impl Game {
    fn new(rng: Rng, depth: u32) -> Game {
        Game { pos: Pos::start(), history: Vec::new(), picked: None, last: None, typed: String::new(), status: String::from("Tu ai albele: clic pe o piesa, apoi pe patrat"), over: false, depth, moves: Vec::new(), rng }
    }

    /// The end of the game for the side to move, if it is one.
    fn end(&mut self) -> bool {
        let p = self.pos;
        let text = if p.legal().is_empty() {
            if p.in_check(p.white) {
                if p.white { "mat: a castigat calculatorul" } else { "mat: ai castigat!" }
            } else {
                "pat: remiza"
            }
        } else if p.bare_kings() {
            "doar regii au ramas: remiza"
        } else {
            return false;
        };
        self.over = true;
        self.status = String::from(text);
        println!("sah: {}", text);
        true
    }

    /// Your move `m` (already checked legal), then the computer's answer.
    fn play(&mut self, m: Move) {
        self.history.push(self.pos);
        self.pos = self.pos.play(m);
        self.last = Some(m);
        self.picked = None;
        self.moves.push(move_text(m));
        println!("sah: tu {}", move_text(m));
        if self.end() {
            return;
        }
        if let Some((reply, nodes)) = choose(&self.pos, self.depth, &mut self.rng) {
            self.pos = self.pos.play(reply);
            self.last = Some(reply);
            self.moves.push(move_text(reply));
            println!("sah: calculatorul {} ({} pozitii cercetate)", move_text(reply), nodes);
            self.status = format!("calculatorul: {}{}", move_text(reply), if self.pos.in_check(true) { " - sah!" } else { "" });
            self.end();
        }
    }

    /// Your move from text ("e2e4", "e7e8q").
    fn typed_move(&mut self, text: &str) {
        let t = text.trim().as_bytes();
        let square = |i: usize| t.get(i..i + 2).and_then(|s| sq(s[0] as i8 - b'a' as i8, s[1] as i8 - b'1' as i8));
        let promo = match t.get(4) {
            Some(b'n') => N,
            Some(b'b') => B,
            Some(b'r') => R,
            Some(b'q') | None => Q,
            _ => -1,
        };
        let found = match (square(0), square(2)) {
            (Some(from), Some(to)) if promo > 0 => self.pos.legal().into_iter().find(|m| m.from == from && m.to == to && (m.promo == 0 || m.promo == promo)),
            _ => None,
        };
        match found {
            Some(m) if !self.over => self.play(m),
            _ => {
                self.status = format!("mutare gresita: {}", text);
                println!("sah: mutare gresita {}", text);
            }
        }
    }

    fn click_square(&mut self, s: u8) {
        if self.over {
            return;
        }
        if let Some(from) = self.picked {
            if let Some(m) = self.pos.legal().into_iter().find(|m| m.from == from && m.to == s && (m.promo == 0 || m.promo == Q)) {
                self.play(m);
                return;
            }
        }
        let p = self.pos.b[s as usize];
        self.picked = (p > 0 && !self.pos.legal().iter().all(|m| m.from != s)).then_some(s);
    }

    fn undo(&mut self) {
        if let Some(p) = self.history.pop() {
            self.pos = p;
            let keep = self.history.len() * 2;
            self.moves.truncate(keep);
            self.over = false;
            self.picked = None;
            self.last = None;
            self.status = String::from("mutarea ta si raspunsul au fost luate inapoi");
            println!("sah: inapoi ({} mutari raman)", self.moves.len());
        }
    }

    fn draw_piece(c: &mut Canvas, x: usize, y: usize, p: i8) {
        let shape = &SHAPES[(p.unsigned_abs() - 1) as usize];
        let (fill, edge) = if p > 0 { (WHITE_PIECE, BLACK_PIECE) } else { (BLACK_PIECE, 0x00_C8_C8_C8) };
        let at = |r: isize, col: isize| r >= 0 && col >= 0 && r < 12 && col < 12 && shape[r as usize].as_bytes()[col as usize] == b'#';
        const S: usize = 4;
        for r in 0..12isize {
            for col in 0..12isize {
                if !at(r, col) {
                    continue;
                }
                let border = !at(r - 1, col) || !at(r + 1, col) || !at(r, col - 1) || !at(r, col + 1);
                c.fill(x + col as usize * S, y + r as usize * S, S, S, if border { edge } else { fill });
            }
        }
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        let targets: Vec<u8> = self.picked.map(|f| self.pos.legal().into_iter().filter(|m| m.from == f).map(|m| m.to).collect()).unwrap_or_default();
        for s in 0..64u8 {
            let (f, r) = ((s % 8) as usize, (s / 8) as usize);
            let (x, y) = (BX + f * SQ, BY + (7 - r) * SQ);
            let mut colour = if (f + r) % 2 == 1 { LIGHT_SQ } else { DARK_SQ };
            if self.last.is_some_and(|m| m.from == s || m.to == s) {
                colour = LAST;
            }
            if self.picked == Some(s) {
                colour = PICKED;
            }
            c.fill(x, y, SQ, SQ, colour);
            let p = self.pos.b[s as usize];
            if p != 0 {
                Game::draw_piece(c, x + 4, y + 4, p);
            }
            if targets.contains(&s) {
                c.fill(x + SQ / 2 - 5, y + SQ / 2 - 5, 10, 10, DOT);
            }
        }
        for i in 0..8 {
            c.text(BX + i * SQ + SQ / 2 - 3, BY + 8 * SQ + 6, &format!("{}", (b'a' + i as u8) as char), DIM, 1);
            c.text(BX - 14, BY + (7 - i) * SQ + SQ / 2 - 4, &format!("{}", i + 1), DIM, 1);
        }
        c.text(PANEL_X, BY, "Sah", TEXT, 3);
        let turn = if self.over { "joc terminat" } else if self.pos.white { "muti tu (albele)" } else { "muta calculatorul" };
        c.text(PANEL_X, BY + 34, turn, TEXT, 1);
        c.text(PANEL_X, BY + 50, &format!("calculatorul vede {} semimutari", self.depth), DIM, 1);
        c.text(PANEL_X, BY + 74, &format!("Scrie: {}_", self.typed), TEXT, 2);
        // The last moves, two per line.
        let lines: Vec<String> = self.moves.chunks(2).enumerate().map(|(i, m)| format!("{:>3}. {}", i + 1, m.join(" "))).collect();
        for (k, l) in lines.iter().rev().take(14).rev().enumerate() {
            c.text(PANEL_X, BY + 104 + k * 14, l, DIM, 1);
        }
        for ((x, y, w, h), label) in [(NEW_BTN, "Joc nou (N)"), (BACK_BTN, "Inapoi (U)")] {
            c.fill(x, y, w, h, BUTTON);
            c.text(x + 12, y + 9, label, TEXT, 2);
        }
        let mut status = self.status.clone();
        if status.len() > 34 {
            status.truncate(34);
        }
        c.text(PANEL_X, H - 30, &status, TEXT, 1);
        win.present_all(c);
    }
}

/// `--verifica`: the move generator against the published perft counts.
fn check() -> i64 {
    let cases: [(&str, u32, u64); 4] = [
        ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -", 3, 8902),
        // Castling, en passant, promotions, pins (the "kiwipete" position).
        ("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq -", 2, 2039),
        // En passant and checks along a rank.
        ("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - -", 3, 2812),
        // Promotions with captures, castling rights lost.
        ("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq -", 2, 264),
    ];
    for (fen, depth, want) in cases {
        let Some(p) = Pos::fen(fen) else {
            println!("sah: verificare: FEN gresit {}", fen);
            return 1;
        };
        let got = p.perft(depth);
        if got != want {
            println!("sah: verificare: perft {} = {}, trebuia {} ({})", depth, got, want, fen);
            return 1;
        }
    }
    let mut rng = Rng::new(Some(3));
    // Mate in one for black (the "fool's mate"): the computer must find Qh4.
    let p = Pos::fen("rnbqkbnr/pppp1ppp/8/4p3/6P1/5P2/PPPPP2P/RNBQKBNR b KQkq -").unwrap_or(Pos::start());
    match choose(&p, 2, &mut rng) {
        Some((m, _)) if move_text(m) == "d8h4" => {}
        other => {
            println!("sah: verificare: matul intr-o mutare negasit ({:?})", other.map(|(m, _)| move_text(m)));
            return 1;
        }
    }
    println!("sah: verificare OK (perft pe {} pozitii, matul intr-o mutare gasit)", cases.len());
    0
}

fn main() -> i64 {
    if cyber_user::args().nth(1) == Some("--verifica") {
        return check();
    }
    let win = match Window::open("Sah", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("sah: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut g = Game::new(Rng::new(noroc::seed_arg()), 2);
    println!("sah: joc nou");
    g.draw(&mut c, &win);
    let inside = |b: (usize, usize, usize, usize), x: usize, y: usize| x >= b.0 && x < b.0 + b.2 && y >= b.1 && y < b.1 + b.3;
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key('\u{1b}') => break,
            Event::Key('\n') => {
                let t = core::mem::take(&mut g.typed);
                if !t.is_empty() {
                    g.typed_move(&t);
                }
            }
            Event::Key('\u{8}') => {
                g.typed.pop();
            }
            Event::Key(k @ ('1' | '2' | '3')) if g.typed.is_empty() => {
                g.depth = k as u32 - '0' as u32;
                println!("sah: calculatorul vede {} semimutari", g.depth);
            }
            Event::Key('N') | Event::Key('n') if g.typed.is_empty() => {
                let rng = Rng::new(Some(g.rng.next()));
                g = Game::new(rng, g.depth);
                println!("sah: joc nou");
            }
            Event::Key('U') | Event::Key('u') if g.typed.is_empty() => g.undo(),
            Event::Key(k) if g.typed.len() < 5 && (k.is_ascii_alphanumeric()) => g.typed.push(k.to_ascii_lowercase()),
            Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                if inside(NEW_BTN, x, y) {
                    let rng = Rng::new(Some(g.rng.next()));
                    g = Game::new(rng, g.depth);
                    println!("sah: joc nou");
                } else if inside(BACK_BTN, x, y) {
                    g.undo();
                } else if x >= BX && y >= BY && x < BX + 8 * SQ && y < BY + 8 * SQ {
                    let (f, r) = ((x - BX) / SQ, 7 - (y - BY) / SQ);
                    g.click_square((r * 8 + f) as u8);
                }
            }
            _ => {}
        }
        g.draw(&mut c, &win);
    }
    0
}
