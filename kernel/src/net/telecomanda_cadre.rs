//! The remote screen's new frames (`CEC3`, hub `telecomanda/PROTOCOL.md` §2, §3, §5-§7; the encoder: `telecomanda/codec`),
//! next to the old ones (`cyber_ecran`, `CEC2`), which stay for the old pages.
//!
//! A page that knows them says so after the greeting: `salut 1 cec3` (or `salut 1 cec3 doar-vedere`: no control in this
//! session, whatever it asks later). From then on [`View`] answers the rows of the new frames and holds the brake: at most
//! [`AHEAD`] frames the page has not confirmed, at most as many a second and as many bytes each as the page asked, never
//! more often than the OS's own limit. This file only decides about frames: the key, the records, the one-time password
//! and who has control stay in `telecomanda.rs`; control is only read here (to tell the page), never given.

use alloc::{format, string::String, vec::Vec};
use cyber_telecomanda::Encoder;

/// How long a new session waits for `salut` before the first old frame (a whole screen the new page could not use).
pub const GREET_MS: u64 = 1_000;
/// Frames on their way that the page has not confirmed; at this many no new one is made, so nothing old waits in a queue.
const AHEAD: u32 = 2;
/// Until the page says otherwise (`ritm`).
const PER_SECOND: u64 = 15;
const BYTES: usize = 65_536;
/// After a mouse or text row the tiles around the mouse go first for this long (they matter only when the budget cuts).
const LOOK_MS: u64 = 300;
/// A page that is there sends `viu` every 10 s.
const SILENT_MS: u64 = 30_000;

/// The new frames of one session.
pub struct View {
    enc: Option<Encoder>,
    size: (usize, usize),
    /// `doar-vedere`: control is refused for the whole session.
    look_only: bool,
    /// The last frame sent and the last one the page confirmed.
    sent: u32,
    seen: u32,
    /// The mouse / text row the last frame told.
    input: u32,
    look_until: u64,
    period_ms: u64,
    budget: usize,
    heard: u64,
    /// The last `MOD ` told.
    mode: &'static str,
    out: Vec<u8>,
}

impl View {
    /// A row of the page, before the others look at it. `true` = it was for the new frames (its answers are in `answers`).
    /// Before `salut` every row goes on as it always did.
    pub fn row(view: &mut Option<View>, row: &str, now: u64, answers: &mut Vec<Vec<u8>>) -> bool {
        if let Some(v) = view {
            v.heard = now;
        }
        let words: Vec<&str> = row.split_whitespace().collect();
        let look_only = match words[..] {
            ["salut", "1", "cec3"] => Some(false),
            ["salut", "1", "cec3", "doar-vedere"] => Some(true),
            _ => None,
        };
        if let Some(look_only) = look_only {
            // A second `salut` starts the frames again, but never takes back `doar-vedere`.
            let look_only = look_only || view.as_ref().is_some_and(|v| v.look_only);
            *view = Some(View {
                enc: None,
                size: (0, 0),
                look_only,
                sent: 0,
                seen: 0,
                input: 0,
                look_until: 0,
                period_ms: 1000 / PER_SECOND,
                budget: BYTES,
                heard: now,
                mode: "",
                out: Vec::new(),
            });
            answers.push(format!("SAL 1 cec3 {}", super::telecomanda_intrari::KNOWS).into_bytes());
            return true;
        }
        let Some(v) = view else { return false };
        match words[..] {
            ["primit", n] => {
                if let Ok(n) = n.parse::<u32>() {
                    v.seen = v.seen.max(n.min(v.sent));
                }
            }
            ["ritm", frames, bytes] => match (frames.parse::<u64>(), bytes.parse::<usize>()) {
                (Ok(f), Ok(b)) if f > 0 => (v.period_ms, v.budget) = (1000 / f.min(1000), b),
                _ => answers.push(Vec::from(&b"TXT REFUZAT: folosire: ritm <cadre pe secunda> <octeti pe cadru>"[..])),
            },
            ["cadru-intreg"] => {
                if let Some(e) = v.enc.as_mut() {
                    e.reset();
                }
            }
            ["verifica"] => {
                let (number, sum) = v.enc.as_ref().map_or((0, 0), Encoder::sent);
                let mut body = Vec::from(&b"HSH "[..]);
                body.extend_from_slice(&number.to_le_bytes());
                body.extend_from_slice(&sum.to_le_bytes());
                answers.push(body);
            }
            ["viu", n] => answers.push(format!("VIU {}", n).into_bytes()),
            ["control" | "parola", ..] if v.look_only => {
                answers.push(Vec::from(&b"TXT CONTROL REFUZAT: sesiunea e doar pentru privit (`salut 1 cec3 doar-vedere`)"[..]));
            }
            _ => return false,
        }
        true
    }

    /// `MOD ...` when what the page may do changed (and once at the start).
    pub fn mode(&mut self, hidden: bool, control: bool) -> Option<String> {
        let now = if hidden { "MOD ascuns" } else if control { "MOD control" } else { "MOD vedere" };
        (core::mem::replace(&mut self.mode, now) != now).then(|| String::from(now))
    }

    /// Nothing at all from the page for too long.
    pub fn silent(&self, now: u64) -> bool {
        now.saturating_sub(self.heard) > SILENT_MS
    }

    /// Whether another frame may leave now.
    pub fn free(&self) -> bool {
        self.sent.wrapping_sub(self.seen) < AHEAD
    }

    /// Time to the next look at the screen; `floor_ms` = the OS's own limit, always the stronger one.
    pub fn period(&self, floor_ms: u64) -> u64 {
        self.period_ms.max(floor_ms)
    }

    /// The message that brings the page from the frame before to `px` (`w` x `h`). `Ok(None)` = nothing changed. `hand` =
    /// the number of the last mouse / text row done before the picture was taken, and where the page's mouse was then.
    pub fn frame(&mut self, px: &[u32], w: usize, h: usize, hand: (u32, (usize, usize)), now: u64) -> Result<Option<&[u8]>, &'static str> {
        if self.enc.is_none() || self.size != (w, h) {
            self.enc = Some(Encoder::new(w, h).map_err(|_| "ecran prea mare pentru CEC3")?);
            self.size = (w, h);
            (self.sent, self.seen) = (0, 0);
        }
        let Some(enc) = self.enc.as_mut() else { return Ok(None) };
        self.out.clear();
        let (input, (x, y)) = hand;
        if input != self.input {
            self.input = input;
            self.look_until = now + LOOK_MS;
        }
        if now < self.look_until {
            enc.look_at(x, y);
        }
        // No moves told: the encoder finds scrolled text by itself.
        match enc.frame(px, w, &[], input, self.budget, &mut self.out) {
            Ok(Some(_)) => {
                self.sent = enc.number();
                Ok(Some(&self.out))
            }
            Ok(None) => Ok(None),
            Err(_) => Err("codorul CEC3 a refuzat ecranul"),
        }
    }
}
