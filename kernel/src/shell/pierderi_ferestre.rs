//! P6-587 (C-210, hub `studiu/2026-12-23_programul-x10/PROGRAM.md` §1b step 0; the question to the OS session in
//! `PROBE-1.md` E-1: "can the engine write the loss of every window during training?"): the loss of every window of a
//! long #513 run, written on the own disk while the run works, so Kronos's "map of difficulty" (E-1) comes for free from
//! the nights before. Off by default: only a row ending in `--pierderi-ferestre` (after `--ferestre-pachet`) asks for it.
//!
//! Nothing new for the board: the per-row losses are the ones every step already reads back (`Plan::step_reads`, and the
//! copies of the micro-batches before the last); the mean of a window's rows is taken on the processor. The files are
//! written next to the checkpoints (at every checkpoint, inside the time the recipe's clock leaves out) and at the end.
//!
//! One folder per run: `<base>/<sha256(signature)[..12]>/` (`proba-…` for a probe), with `semnatura.txt` (the run's
//! checkpoint signature) and one file per piece, `p<first step, 9 digits>.kpf`. A resumed run writes its pieces again
//! from the step after its checkpoint (the same numbers: the run is bit for bit the one never cut). The format
//! (little-endian):
//!
//! ```text
//! "KPF1"                          4 bytes
//! u32 windows per micro-batch     (the batch, `--lot-513`)
//! u32 micro-batches per step      (the accumulation)
//! u32 rows per window             (the loss rows the board gives one window: context in tokens, patches in the patch phase)
//! u64 first step                  (1-based, as in the report)
//! u64 index in ferestre.bin of the first window (u64::MAX when the batches are not a window list)
//! u32 steps
//! steps × micro × windows × f32   the mean loss of each window, in the order of the list:
//!                                 window (first index) + (step − first step) · micro · windows + m · windows + j
//! SHA-256 of everything above      32 bytes
//! ```

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const MAGIC: &[u8; 4] = b"KPF1";
const HEADER: usize = 4 + 4 + 4 + 4 + 8 + 8 + 4;
/// The folder of the pieces on the board (the own disk) and in SIMULARE.
pub const BASE: &str = "/disk/antrenare/pierderi-ferestre";
pub const BASE_SIM: &str = "/tmp/pierderi-ferestre";
/// `first_window` when the batches are not a window list (synthetic or S141's draw).
pub const NO_WINDOW: u64 = u64::MAX;

/// One piece read back.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub numar: u32,
    pub per_step: u32,
    pub rows: u32,
    pub first_step: u64,
    pub first_window: u64,
    pub steps: u32,
    pub losses: Vec<f32>,
}

pub fn encode(p: &Piece) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + 4 * p.losses.len() + 32);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&p.numar.to_le_bytes());
    out.extend_from_slice(&p.per_step.to_le_bytes());
    out.extend_from_slice(&p.rows.to_le_bytes());
    out.extend_from_slice(&p.first_step.to_le_bytes());
    out.extend_from_slice(&p.first_window.to_le_bytes());
    out.extend_from_slice(&p.steps.to_le_bytes());
    for x in &p.losses {
        out.extend_from_slice(&x.to_le_bytes());
    }
    let sha = super::punct_control::sha256(&out);
    out.extend_from_slice(&sha);
    out
}

pub fn decode(b: &[u8]) -> Result<Piece, String> {
    if b.len() < HEADER + 32 || &b[..4] != MAGIC {
        return Err(String::from("nu e un fisier KPF1"));
    }
    let (body, sha) = b.split_at(b.len() - 32);
    if super::punct_control::sha256(body)[..] != sha[..] {
        return Err(String::from("SHA-256 nu se potriveste"));
    }
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let u64_at = |i: usize| u64::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3], b[i + 4], b[i + 5], b[i + 6], b[i + 7]]);
    let (numar, per_step, rows, first_step, first_window, steps) = (u32_at(4), u32_at(8), u32_at(12), u64_at(16), u64_at(24), u32_at(32));
    let n = steps as usize * per_step as usize * numar as usize;
    if body.len() != HEADER + 4 * n {
        return Err(format!("{} pasi x {} x {} ferestre cer {} octeti, fisierul are {}", steps, per_step, numar, HEADER + 4 * n + 32, b.len()));
    }
    let losses = body[HEADER..].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    Ok(Piece { numar, per_step, rows, first_step, first_window, steps, losses })
}

/// The mean loss of each of `windows` windows over the per-row losses of one step (the windows one after another, each
/// with the same number of rows). `None` when the rows do not split evenly.
pub fn window_means(rows: &[f32], windows: usize) -> Option<(usize, Vec<f32>)> {
    if windows == 0 || rows.is_empty() || !rows.len().is_multiple_of(windows) {
        return None;
    }
    let per = rows.len() / windows;
    let means = rows.chunks_exact(per).map(|w| (w.iter().map(|&x| x as f64).sum::<f64>() / per as f64) as f32).collect();
    Some((per, means))
}

/// The windows' losses of a run, gathered step after step and written piece by piece.
pub struct Jurnal {
    dir: String,
    sig: String,
    numar: usize,
    per_step: usize,
    rows: usize,
    first_step: u64,
    first_window: u64,
    steps: u32,
    losses: Vec<f32>,
    /// Pieces written (and read back the same), windows in them, bytes.
    pub files: usize,
    pub windows: u64,
    pub bytes: u64,
    /// The first thing that went wrong (the journal stops there; the run goes on).
    pub failed: Option<String>,
    /// The hardest and the easiest window seen: (loss, step, index in the list or the position in the step).
    hardest: Option<(f32, u64, u64, bool)>,
    easiest: Option<(f32, u64, u64, bool)>,
}

impl Jurnal {
    /// The journal of the run with checkpoint signature `sig` (`probe`: a probe's folder), `numar` windows per micro-batch,
    /// `per_step` micro-batches per step, under `base`.
    pub fn new(base: &str, sig: &str, probe: bool, numar: usize, per_step: usize) -> Self {
        let id = super::antrenare::sha256_hex(sig.as_bytes());
        let dir = format!("{}/{}{}", base, if probe { "proba-" } else { "" }, &id[..12]);
        Jurnal {
            dir,
            sig: String::from(sig),
            numar,
            per_step: per_step.max(1),
            rows: 0,
            first_step: 0,
            first_window: NO_WINDOW,
            steps: 0,
            losses: Vec::new(),
            files: 0,
            windows: 0,
            bytes: 0,
            failed: None,
            hardest: None,
            easiest: None,
        }
    }

    pub fn dir(&self) -> &str {
        &self.dir
    }

    /// Step `step` (1-based) is done: its per-row losses (every micro-batch, in order) and its first window in the list.
    pub fn add(&mut self, step: u64, first: Option<(usize, u64)>, rows: &[f32]) {
        if self.failed.is_some() {
            return;
        }
        let n = self.numar * self.per_step;
        let Some((per, means)) = window_means(rows, n) else {
            self.failed = Some(format!("pasul {}: {} randuri de pierdere nu se impart la {} ferestre", step, rows.len(), n));
            return;
        };
        let window = first.map_or(NO_WINDOW, |(i, _)| i as u64);
        // A new piece when the rows per window change (the patch phase), or the steps do not follow (a list with gaps).
        let follows = self.steps > 0
            && per == self.rows
            && step == self.first_step + self.steps as u64
            && (window == NO_WINDOW) == (self.first_window == NO_WINDOW)
            && (window == NO_WINDOW || window == self.first_window + self.steps as u64 * n as u64);
        if self.steps > 0 && !follows {
            self.flush();
        }
        if self.steps == 0 {
            self.rows = per;
            self.first_step = step;
            self.first_window = window;
        }
        for (j, &x) in means.iter().enumerate() {
            let at = if window == NO_WINDOW { j as u64 } else { window + j as u64 };
            if x.is_finite() {
                if self.hardest.is_none_or(|h| x > h.0) {
                    self.hardest = Some((x, step, at, window != NO_WINDOW));
                }
                if self.easiest.is_none_or(|e| x < e.0) {
                    self.easiest = Some((x, step, at, window != NO_WINDOW));
                }
            }
        }
        self.losses.extend(means);
        self.steps += 1;
    }

    /// Writes the steps gathered since the last piece (nothing when there are none), reads the file back, and starts a
    /// new piece. A failure stops the journal (one row in the report says why); the run goes on.
    pub fn flush(&mut self) {
        if self.steps == 0 || self.failed.is_some() {
            return;
        }
        let piece = Piece {
            numar: self.numar as u32,
            per_step: self.per_step as u32,
            rows: self.rows as u32,
            first_step: self.first_step,
            first_window: self.first_window,
            steps: self.steps,
            losses: core::mem::take(&mut self.losses),
        };
        self.steps = 0;
        let bytes = encode(&piece);
        let path = format!("{}/p{:09}.kpf", self.dir, piece.first_step);
        let wrote = (|| -> Result<(), String> {
            if self.files == 0 {
                crate::fs::create_dirs(&self.dir).map_err(|e| format!("{}: {}", self.dir, e.message()))?;
                crate::revenire::write_file(&format!("{}/semnatura.txt", self.dir), format!("{}\n", self.sig).as_bytes())?;
            }
            crate::revenire::write_file(&path, &bytes)?;
            let back = crate::fs::read_all(&path).map_err(|e| format!("{}: recitirea: {}", path, e.message()))?;
            match decode(&back) {
                Ok(p) if p == piece => Ok(()),
                Ok(_) => Err(format!("{}: recitit altfel decat s-a scris", path)),
                Err(e) => Err(format!("{}: recitit: {}", path, e)),
            }
        })();
        match wrote {
            Ok(()) => {
                self.files += 1;
                self.windows += piece.losses.len() as u64;
                self.bytes += bytes.len() as u64;
            }
            Err(e) => self.failed = Some(e),
        }
    }

    /// The report's row at the end of the run.
    pub fn line(&self, p: &str, tag: &str) -> String {
        let at = |w: Option<(f32, u64, u64, bool)>| {
            w.map_or(String::from("-"), |(x, s, i, known)| {
                if known { format!("{:.4} (pasul {}, fereastra {} din ferestre.bin)", x, s, i) } else { format!("{:.4} (pasul {}, a {}-a fereastra a pasului)", x, s, i + 1) }
            })
        };
        format!(
            "{}: kronos --gpu: {}: pierderea pe fereastra (--pierderi-ferestre, P6-587, C-210): {} ferestre in {} fisiere ({} KiB) in {}, fiecare recitit la fel; cea mai grea {}, cea mai usoara {}{}",
            p, tag, self.windows, self.files, self.bytes >> 10, self.dir, at(self.hardest), at(self.easiest),
            match &self.failed {
                Some(e) => format!("; OPRIT: {} (antrenarea a mers mai departe)", e),
                None => String::new(),
            }
        )
    }
}

/// The format and the means on numbers written by hand: two steps of 2 micro-batches × 2 windows × 3 rows, a piece
/// encoded and decoded the same, one bit changed = refused, rows that do not split = `None`.
pub fn self_test() -> bool {
    let rows: Vec<f32> = (0..12).map(|i| i as f32).collect();
    let Some((per, m)) = window_means(&rows, 4) else { return false };
    if per != 3 || m != [1.0, 4.0, 7.0, 10.0] || window_means(&rows, 5).is_some() || window_means(&[], 1).is_some() {
        return false;
    }
    let p = Piece { numar: 2, per_step: 2, rows: 3, first_step: 4001, first_window: 96_000, steps: 2, losses: [m.clone(), m].concat() };
    let mut b = encode(&p);
    if b.len() != HEADER + 32 + 32 || decode(&b).as_ref() != Ok(&p) {
        return false;
    }
    b[HEADER + 5] ^= 1;
    decode(&b).is_err()
}
