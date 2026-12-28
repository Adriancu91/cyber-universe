//! P6-157 (C-161 points 3 + 5): the first whole training run inside the OS, on the processor. `antrenare mini` joins
//! the pieces that until now ran apart: Kronos's training data (P6-150, checked as Kronos checks it at start-up), the
//! batches drawn exactly as Kronos draws them (P6-153: batch k of a run = `antrenare date --lot` batch k), Cyber-GPU's
//! CPU oracle of a whole training step (`gpu_compute::train`: forward → loss → backward → clipping at 1.0 → AdamW) and
//! the checkpoint with the safe rewrite (P6-151). The model is the golden step's small shape (2 layers, E 64, 4 heads)
//! on Kronos's vocabulary (16 384 symbols), initialised from our own generator (not PyTorch's: nothing to compare with
//! bit for bit — the verdict is whether the loss goes down). A run can continue from its checkpoint (weights + AdamW
//! state), with the next hour's batch seed as Kronos computes it (`samanta * 1_000_003 + pasi_total`).
//! Nothing here touches the board; the board's training programs replace the oracle step by step (C-161 point 4).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use gpu_compute::train::{self, AdamW, Arch, Batch};

use super::date_bucati::{self, Mt19937};
use super::punct_control::{self, Checkpoint};

const USAGE: &str = "folosire: antrenare mini [dosar] [--pasi <1..1000>] [--lot <numar 1..16> <context 1..256>] [--vocabular <64..16384>] [--samanta <s>] [--lr <x>] [--salveaza <cale>] [--din <cale>] [--placa-sim [--atentie simpla|p|placi|placi-p] [--mixt] [--lipit] [--recalcul] [--fara-oracol]]";

/// Kronos's vocabulary (#513 and #651: 16 384 symbols) — the default; a smaller one only for data whose symbols fit
/// (the QEMU test: on the processor without KVM one step with 16 384 takes ~50 s).
pub const VOCAB: usize = train::M513.vocab;
/// The width of the uniform start values: standard deviation 0.02, as GPT-2's initialisation (0.02 · √3).
const INIT_HALF_WIDTH: f64 = 0.034_641_016;
/// Over how many steps the start and the end of the loss curve are averaged.
const WINDOW: usize = 5;
/// The checkpoint's kind (meta `fel`), so `--din` refuses the golden step's checkpoints.
const KIND: &str = "antrenare-mini";

pub fn arch(vocab: usize, context: usize) -> Arch {
    Arch { vocab, ctx: context, n_emb: 64, heads: 4, layers: 2 }
}

/// The start weights: weights uniform in ±0.0346 (std 0.02), biases 0, LayerNorm weights 1. The generator is seeded with
/// `samanta + 1`, apart from the batches' generator (seeded with `samanta`, as Kronos), so the batches stay those of
/// `antrenare date --lot`.
pub fn initial(a: &Arch, samanta: u64) -> Vec<Vec<f32>> {
    let mut g = Mt19937::new(samanta.wrapping_add(1));
    a.tensors()
        .iter()
        .map(|t| {
            let n = t.elements();
            let leaf = t.name.rsplit('.').nth(1).unwrap_or("");
            if t.name.ends_with("bias") {
                alloc::vec![0.0f32; n]
            } else if leaf.starts_with("ln") {
                alloc::vec![1.0f32; n]
            } else {
                (0..n).map(|_| ((g.next_u32() as f64 / 4_294_967_296.0 * 2.0 - 1.0) * INIT_HALF_WIDTH) as f32).collect()
            }
        })
        .collect()
}

/// Natural logarithm for the start-loss reference (no libm): ln x = 2·atanh((x−1)/(x+1)), after halving to [1, 2).
pub fn ln(mut x: f64) -> f64 {
    let mut k = 0.0;
    while x >= 2.0 {
        x /= 2.0;
        k += 1.0;
    }
    let z = (x - 1.0) / (x + 1.0);
    let (mut term, mut sum) = (z, 0.0);
    for n in 0..30 {
        sum += term / (2 * n + 1) as f64;
        term *= z * z;
    }
    2.0 * sum + k * core::f64::consts::LN_2
}

/// The largest relative difference between two sets of tensors: max |a − b| / max |b|.
pub fn rel_dev(a: &[Vec<f32>], b: &[Vec<f32>]) -> f64 {
    let (mut diff, mut scale) = (0.0f64, 1e-12f64);
    for (x, y) in a.iter().flatten().zip(b.iter().flatten()) {
        diff = diff.max((*x as f64 - *y as f64).abs());
        scale = scale.max((*y as f64).abs());
    }
    diff / scale
}

/// P6-164: the batches of `test-placa --antrenare-mini` (the board run): where they come from and the (inputs, targets)
/// of every step.
pub struct BoardBatches {
    pub source: String,
    /// P6-184: true when no data folder was found and the batches are the synthetic MT19937 ones (seed 0x164).
    pub synthetic: bool,
    pub batches: Vec<(Vec<u32>, Vec<u32>)>,
}

/// P6-164: `steps` batches of `numar` × `context` for the board run, read-only. Kronos's data when a folder of
/// [`date_bucati::DIRS`] has an `index.json` (checked as Kronos checks it; the batches exactly as Kronos draws them, the
/// first hour's generator with seed 0, as `antrenare mini` with no options). Without any data: synthetic batches from
/// MT19937 (seed 0x164) over the whole vocabulary — the step's numbers are judged against the oracle either way. Data
/// that is there but fails the check is an error (never replaced in silence).
pub fn board_batches(numar: usize, context: usize, steps: usize) -> Result<BoardBatches, String> {
    // P6-260: in a board cycle the synthetic batches, even with data on the stick (see `BOARD_SYNTH_BATCHES_IN_CYCLE`).
    let cycle_synth = crate::drivers::gpu_tur::BOARD_SYNTH_BATCHES_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst);
    let found = if cycle_synth { None } else { date_bucati::DIRS.iter().find(|d| crate::fs::size(&format!("{}/index.json", d)).is_ok()) };
    let Some(dir) = found else {
        let mut g = Mt19937::new(0x164);
        let batches = (0..steps)
            .map(|_| {
                let (mut x, mut y) = (Vec::with_capacity(numar * context), Vec::with_capacity(numar * context));
                for _ in 0..numar {
                    let row: Vec<u32> = (0..=context).map(|_| g.next_u32() % VOCAB as u32).collect();
                    x.extend_from_slice(&row[..context]);
                    y.extend_from_slice(&row[1..]);
                }
                (x, y)
            })
            .collect();
        return Ok(BoardBatches {
            synthetic: true,
            source: if cycle_synth {
                String::from("loturi sintetice (MT19937, samanta 0x164; in ciclul de pe placa datele reale nu se folosesc inca: verdictele sunt masurate pe loturile sintetice, C-168 p.2 vine separat)")
            } else {
                format!("loturi sintetice (MT19937, samanta 0x164; nu exista {}/index.json sau {}/index.json)", date_bucati::DIRS[0], date_bucati::DIRS[1])
            },
            batches,
        });
    };
    let ix = date_bucati::read_index(dir)?;
    let c = date_bucati::check(&ix, None);
    if !c.ok() {
        return Err(format!("datele din {} nu trec verificarea lui Kronos ({} probleme)", dir, c.wrong.len()));
    }
    if !date_bucati::generator_matches_torch() {
        return Err(String::from("generatorul nu da valorile PyTorch de referinta"));
    }
    let mut g = Mt19937::new(date_bucati::batch_seed(0, 0));
    let mut batches = Vec::with_capacity(steps);
    for k in 0..steps {
        let (x, y) = date_bucati::positions(&mut g, ix.total, numar, context as u64).and_then(|p| date_bucati::batch(&ix, &p, context as u64))?;
        if let Some(bad) = x.iter().chain(y.iter()).find(|&&s| s as usize >= VOCAB) {
            return Err(format!("lotul pasului {}: simbolul {} e in afara vocabularului ({})", k + 1, bad, VOCAB));
        }
        batches.push((x, y));
    }
    Ok(BoardBatches {
        synthetic: false,
        source: format!("datele lui Kronos din {} ({} simboluri, verificate ca la Kronos, amprenta {}; loturile ca Kronos, samanta 0)", dir, ix.total, date_bucati::fingerprint(&ix)),
        batches,
    })
}

/// P6-427 (C191-7 step 4, a night): the batches of a #513 run, handed out one step at a time. From the disk only the
/// positions are kept (8 bytes per window: ~29 MB for 600 000 steps of lot 6, against ~15 GB for the batches
/// themselves); each batch is read when its step is prepared (`get`), while the board still works the step before, so
/// the read hides behind the board. A resumed run draws the same positions and reads only from its own step on.
/// Synthetic batches (no data on the disk, or the board cycle's) stay in RAM as before.
pub struct Loturi513 {
    pub source: String,
    /// P6-184: true when the batches are the synthetic MT19937 ones (seed 0x164).
    pub synthetic: bool,
    len: usize,
    /// P6-435 d: batches per step (1; 2 with `--adunare-loturi`: micro-batch 0, then 1, drawn one after the other).
    per_step: usize,
    from: Sursa513,
    /// The last batches handed out (step, batch): the step loop asks again for the batch `prepare` just read.
    recent: core::cell::RefCell<Vec<(usize, (Vec<u32>, Vec<u32>))>>,
    /// Batches read from the disk, the µs all the reads took, the longest read (µs).
    reads: core::cell::Cell<(usize, u64, u64)>,
    /// The first read that failed (step, why): the step loop's error carries no text, the report does.
    failed: core::cell::RefCell<Option<(usize, String)>>,
    /// P6-599 (K5, Cyber-GPU `ckpt_guard`): the SHA-256 of the package's `ferestre.bin` and of the `index.json` its windows
    /// point into, for the checkpoint's signature; `None` = batches not read from a package (or SIMULARE's lists).
    pub data_sha: Option<(String, String)>,
}

enum Sursa513 {
    Ram(Vec<(Vec<u32>, Vec<u32>)>),
    Disc { ix: date_bucati::Index, pos: Vec<u64>, numar: usize, context: u64 },
    /// P6-519 step 2: the windows of Kronos's patch phase; a batch = (the windows `[lot, (n + 1)·K]`, no targets: the
    /// patch plan reads inputs and targets from the same windows).
    Bucati(super::antrenare_ferestre::Bucati513),
}

/// P6-427: how many recent batches `Loturi513` keeps (the step being prepared and the step running, with margin).
/// P6-447: 12 (with four batches per step, two steps = 8 batches).
const RECENT_513: usize = 12;

impl Loturi513 {
    /// The batches already in RAM (the synthetic ones; the tests).
    pub fn din_ram(b: BoardBatches) -> Self {
        Loturi513 {
            len: b.batches.len(),
            per_step: 1,
            source: b.source,
            synthetic: b.synthetic,
            from: Sursa513::Ram(b.batches),
            recent: core::cell::RefCell::new(Vec::new()),
            reads: core::cell::Cell::new((0, 0, 0)),
            failed: core::cell::RefCell::new(None),
            data_sha: None,
        }
    }

    /// Batches read from `ix` at `pos` (`numar` windows per step, step after step), one step at a time.
    fn pe_disc(source: String, ix: date_bucati::Index, pos: Vec<u64>, numar: usize, context: u64) -> Result<Self, String> {
        if numar == 0 || pos.is_empty() || pos.len() % numar != 0 {
            return Err(format!("loturile pe disc: {} pozitii nu fac pasi intregi de {}", pos.len(), numar));
        }
        Ok(Loturi513 {
            len: pos.len() / numar,
            per_step: 1,
            source,
            synthetic: false,
            from: Sursa513::Disc { ix, pos, numar, context },
            recent: core::cell::RefCell::new(Vec::new()),
            reads: core::cell::Cell::new((0, 0, 0)),
            failed: core::cell::RefCell::new(None),
            data_sha: None,
        })
    }

    /// P6-519 step 2: the patch windows of `w`, micro-batch after micro-batch (then [`Loturi513::with_micro`], as any list).
    pub fn bucati(source: String, w: super::antrenare_ferestre::Bucati513) -> Self {
        Loturi513 {
            len: w.micro_batches(),
            per_step: 1,
            source,
            synthetic: false,
            from: Sursa513::Bucati(w),
            recent: core::cell::RefCell::new(Vec::new()),
            reads: core::cell::Cell::new((0, 0, 0)),
            failed: core::cell::RefCell::new(None),
            data_sha: None,
        }
    }

    /// P6-519 steps 3-4: the first window of step `step` (0-based) of a window list: (its index, where it starts).
    pub fn first_window(&self, step: usize) -> Option<(usize, u64)> {
        match &self.from {
            Sursa513::Bucati(w) => w.start_of(step * self.per_step),
            Sursa513::Disc { pos, numar, .. } => {
                let i = step * self.per_step * numar;
                pos.get(i).map(|s| (i, *s))
            }
            Sursa513::Ram(_) => None,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    /// P6-435 d: the same batches handed out `per` to a step (micro-batch i of step k = batch k·per + i, in the order
    /// they were drawn). Refuses a count of batches that does not make whole steps.
    pub fn with_micro(mut self, per: usize) -> Result<Self, String> {
        if per == 0 || self.len % per != 0 || self.per_step != 1 {
            return Err(format!("loturile: {} loturi nu fac pasi intregi de cate {}", self.len, per));
        }
        self.len /= per;
        self.per_step = per;
        Ok(self)
    }

    /// P6-435 d: micro-batch `i` of step `k` (0-based). With one batch per step, `micro(k, 0)` = [`Loturi513::get`].
    pub fn micro(&self, k: usize, i: usize) -> Result<(Vec<u32>, Vec<u32>), String> {
        if k >= self.len || i >= self.per_step {
            return Err(format!("lotul {} al pasului {} nu exista ({} pasi, {} loturi pe pas)", i + 1, k + 1, self.len, self.per_step));
        }
        self.batch(k * self.per_step + i)
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// True when the batches come from the disk one at a time.
    pub fn pe_disc_rand(&self) -> bool {
        matches!(self.from, Sursa513::Disc { .. } | Sursa513::Bucati(_))
    }

    /// (batches read from the disk, µs in all, the longest read in µs).
    pub fn citiri(&self) -> (usize, u64, u64) {
        self.reads.get()
    }

    /// The first failed read: (step, 1-based; why).
    pub fn esec(&self) -> Option<(usize, String)> {
        self.failed.borrow().clone()
    }

    /// The batch of step `k` (0-based): (inputs, targets). From the disk it is read now (or taken from the last few).
    /// P6-435 d: with two batches per step, the step's last micro-batch (the one on the plan's own batch area).
    pub fn get(&self, k: usize) -> Result<(Vec<u32>, Vec<u32>), String> {
        if k >= self.len {
            return Err(format!("lotul pasului {} nu exista ({} pasi)", k + 1, self.len));
        }
        self.batch(k * self.per_step + self.per_step - 1)
    }

    /// The `k`-th batch drawn (0-based), whatever the step.
    pub(super) fn batch(&self, k: usize) -> Result<(Vec<u32>, Vec<u32>), String> {
        match &self.from {
            Sursa513::Ram(b) => Ok(b[k].clone()),
            from => {
                if let Some((_, b)) = self.recent.borrow().iter().find(|(s, _)| *s == k) {
                    return Ok(b.clone());
                }
                let t0 = crate::time::since_boot_us().unwrap_or(0);
                let fail = |why: String| -> String {
                    let mut f = self.failed.borrow_mut();
                    if f.is_none() {
                        *f = Some((k / self.per_step + 1, why.clone()));
                    }
                    why
                };
                let (x, y) = match from {
                    Sursa513::Disc { ix, pos, numar, context } => date_bucati::batch(ix, &pos[k * numar..(k + 1) * numar], *context).map_err(fail)?,
                    Sursa513::Bucati(w) => (w.batch(k).map_err(fail)?, Vec::new()),
                    Sursa513::Ram(_) => return Err(fail(String::from("loturile: sursa gresita"))),
                };
                if let Some(bad) = x.iter().chain(y.iter()).find(|&&s| s as usize >= VOCAB) {
                    return Err(fail(format!("lotul pasului {}: simbolul {} e in afara vocabularului ({})", k / self.per_step + 1, bad, VOCAB)));
                }
                let us = crate::time::since_boot_us().unwrap_or(0).saturating_sub(t0);
                let (n, all, most) = self.reads.get();
                self.reads.set((n + 1, all + us, most.max(us)));
                let mut r = self.recent.borrow_mut();
                if r.len() >= RECENT_513 {
                    r.remove(0);
                }
                r.push((k, (x.clone(), y.clone())));
                Ok((x, y))
            }
        }
    }
}

/// P6-427: the batches of a #513 run in SIMULARE / without `--date-reale`: the same batches as [`board_batches`]
/// (Kronos's data with seed 0 when the disk has them, else the synthetic ones), but the data ones drawn one at a time.
pub fn board_batches_513(numar: usize, context: usize, steps: usize) -> Result<Loturi513, String> {
    let cycle_synth = crate::drivers::gpu_tur::BOARD_SYNTH_BATCHES_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst);
    let found = if cycle_synth { None } else { date_bucati::DIRS.iter().find(|d| crate::fs::size(&format!("{}/index.json", d)).is_ok()) };
    let Some(dir) = found else {
        return board_batches(numar, context, steps).map(Loturi513::din_ram);
    };
    let ix = date_bucati::read_index(dir)?;
    let c = date_bucati::check(&ix, None);
    if !c.ok() {
        return Err(format!("datele din {} nu trec verificarea lui Kronos ({} probleme)", dir, c.wrong.len()));
    }
    if !date_bucati::generator_matches_torch() {
        return Err(String::from("generatorul nu da valorile PyTorch de referinta"));
    }
    // The same generator, drawn in the same order as `board_batches` (positions only; the windows are read per step).
    let mut g = Mt19937::new(date_bucati::batch_seed(0, 0));
    let mut pos = Vec::with_capacity(steps * numar);
    for _ in 0..steps {
        pos.extend(date_bucati::positions(&mut g, ix.total, numar, context as u64)?);
    }
    let source = format!(
        "datele lui Kronos din {} ({} simboluri, verificate ca la Kronos, amprenta {}; loturile ca Kronos, samanta 0; trase pe rand, cate unul inaintea fiecarui pas, P6-427)",
        dir, ix.total, date_bucati::fingerprint(&ix)
    );
    Loturi513::pe_disc(source, ix, pos, numar, context as u64)
}

/// P6-427: the batches of the same `steps` read both ways — all at once ([`board_batches`]) and one at a time
/// ([`board_batches_513`], asked out of order, twice, past the recent ones) — are the same bits. Needs the data on the
/// disk (the SIMULARE test disk has them); without data both are the synthetic ones, also compared.
pub fn batches_513_stream_self_test(numar: usize, context: usize, steps: usize) -> Result<(bool, bool), String> {
    let all = board_batches(numar, context, steps)?;
    let one = board_batches_513(numar, context, steps)?;
    let order: Vec<usize> = (0..steps).chain((0..steps).rev()).chain([0, steps - 1, steps / 2]).collect();
    let mut same = one.len() == all.batches.len() && one.synthetic == all.synthetic;
    for k in order {
        same &= one.get(k)? == all.batches[k];
    }
    same &= one.get(steps).is_err();
    Ok((same, one.pe_disc_rand()))
}

fn mean(v: &[f32]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64
}

/// What the run starts from: fresh weights, or a checkpoint of an earlier run.
struct Start {
    params: Vec<Vec<f32>>,
    adam: AdamW,
    done: u64,
    samanta: u64,
    numar: usize,
    context: usize,
    vocab: usize,
    lr: f64,
}

fn meta<'a>(c: &'a Checkpoint, k: &str) -> Option<&'a str> {
    c.meta.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
}

fn from_checkpoint(path: &str) -> Result<Start, String> {
    let c = punct_control::load(path)?;
    if meta(&c, "fel") != Some(KIND) {
        return Err(format!("{}: nu e un punct de control al lui `antrenare mini` (fel = {:?})", path, meta(&c, "fel")));
    }
    let num = |k: &str| meta(&c, k).and_then(|v| v.parse::<u64>().ok()).ok_or_else(|| format!("{}: lipseste {}", path, k));
    let (done, samanta, numar, context, t) = (num("pas")?, num("samanta")?, num("lot")? as usize, num("context")? as usize, num("adam_t")?);
    let vocab = num("vocabular")? as usize;
    let lr = meta(&c, "lr").and_then(|v| v.parse::<f64>().ok()).ok_or_else(|| format!("{}: lipseste lr", path))?;
    let a = arch(vocab, context);
    let specs = a.tensors();
    let take = |prefix: &str| -> Result<Vec<Vec<f32>>, String> {
        specs
            .iter()
            .map(|s| {
                let name = format!("{}{}", prefix, s.name);
                match c.tensors.iter().find(|(n, _)| *n == name) {
                    Some((_, v)) if v.len() == s.elements() => Ok(v.clone()),
                    Some(_) => Err(format!("{}: {} are alta marime", path, name)),
                    None => Err(format!("{}: lipseste tensorul {}", path, name)),
                }
            })
            .collect()
    };
    let params = take("")?;
    let mut adam = AdamW::new(&params, lr, 0.9, 0.999, 1e-8, 0.1);
    adam.m = take("adam.m.")?;
    adam.v = take("adam.v.")?;
    adam.t = t as u32;
    Ok(Start { params, adam, done, samanta, numar, context, vocab, lr })
}

fn to_checkpoint(a: &Arch, s: &Start, losses: &[f32], data: &str) -> Checkpoint {
    let specs = a.tensors();
    let mut tensors = Vec::with_capacity(3 * specs.len());
    for (prefix, set) in [("", &s.params), ("adam.m.", &s.adam.m), ("adam.v.", &s.adam.v)] {
        for (spec, t) in specs.iter().zip(set.iter()) {
            tensors.push((format!("{}{}", prefix, spec.name), t.clone()));
        }
    }
    let m = |k: &str, v: String| (k.to_string(), v);
    Checkpoint {
        meta: alloc::vec![
            m("fel", KIND.to_string()),
            m("arhitectura", format!("vocabular {}, context {}, E {}, {} capete, {} straturi", a.vocab, a.ctx, a.n_emb, a.heads, a.layers)),
            m("pas", format!("{}", s.done)),
            m("adam_t", format!("{}", s.adam.t)),
            m("lr", format!("{}", s.lr)),
            m("samanta", format!("{}", s.samanta)),
            m("lot", format!("{}", s.numar)),
            m("context", format!("{}", s.context)),
            m("vocabular", format!("{}", s.vocab)),
            m("date", data.to_string()),
            m("pierdere_ultima", losses.last().map_or(String::from("-"), |l| format!("{:.6}", l))),
        ],
        tensors,
    }
}

/// `antrenare mini …`: rows for the shell.
pub fn command(args: &[&str]) -> Vec<String> {
    let mut rows = Vec::new();
    let (mut dir, mut steps, mut lot, mut vocab, mut samanta, mut lr, mut save, mut from): (
        Option<&str>,
        usize,
        Option<(usize, usize)>,
        Option<usize>,
        Option<u64>,
        Option<f64>,
        Option<&str>,
        Option<&str>,
    ) = (None, 20, None, None, None, None, None, None);
    // P6-158: the step done by the board's list on the simulated board (test builds), with the oracle beside it.
    let (mut board_sim, mut no_oracle) = (false, false);
    // P6-159: which arena / attention programs the simulated board's list uses (`--atentie`, only with `--placa-sim`).
    let mut layout: Option<&str> = None;
    // P6-166: every matmul of the simulated board's step on `mm_tc` (f16 + loss scale; only with `--placa-sim`).
    let mut mixed = false;
    // P6-170: `ln_back_res` + `mm_train_gelu` glued into the step, beside the plain list (the same bits expected).
    let mut fused = false;
    // P6-171: the activations recomputed in the backward pass (one set of layer buffers), beside the plain list.
    let mut recompute = false;
    let mut i = 0;
    while i < args.len() {
        let next = |k: usize| args.get(i + k).copied();
        match args[i] {
            "--pasi" => match next(1).and_then(|v| v.parse::<usize>().ok()) {
                Some(n) if (1..=1000).contains(&n) => {
                    steps = n;
                    i += 2;
                }
                _ => return alloc::vec![String::from(USAGE)],
            },
            "--lot" => match (next(1).and_then(|v| v.parse::<usize>().ok()), next(2).and_then(|v| v.parse::<usize>().ok())) {
                (Some(b), Some(t)) if (1..=16).contains(&b) && (1..=256).contains(&t) => {
                    lot = Some((b, t));
                    i += 3;
                }
                _ => return alloc::vec![String::from(USAGE)],
            },
            "--vocabular" => match next(1).and_then(|v| v.parse::<usize>().ok()) {
                Some(v) if (64..=VOCAB).contains(&v) => {
                    vocab = Some(v);
                    i += 2;
                }
                _ => return alloc::vec![String::from(USAGE)],
            },
            "--samanta" => match next(1).and_then(|v| v.parse::<u64>().ok()) {
                Some(s) => {
                    samanta = Some(s);
                    i += 2;
                }
                None => return alloc::vec![String::from(USAGE)],
            },
            "--lr" => match next(1).and_then(|v| v.parse::<f64>().ok()) {
                Some(x) if x > 0.0 && x < 1.0 => {
                    lr = Some(x);
                    i += 2;
                }
                _ => return alloc::vec![String::from(USAGE)],
            },
            "--salveaza" if next(1).is_some() => {
                save = next(1);
                i += 2;
            }
            "--din" if next(1).is_some() => {
                from = next(1);
                i += 2;
            }
            "--placa-sim" => {
                board_sim = true;
                i += 1;
            }
            "--atentie" if next(1).is_some() => {
                layout = next(1);
                i += 2;
            }
            "--fara-oracol" => {
                no_oracle = true;
                i += 1;
            }
            "--mixt" => {
                mixed = true;
                i += 1;
            }
            "--lipit" => {
                fused = true;
                i += 1;
            }
            "--recalcul" => {
                recompute = true;
                i += 1;
            }
            x if !x.starts_with("--") && dir.is_none() => {
                dir = Some(x);
                i += 1;
            }
            _ => return alloc::vec![String::from(USAGE)],
        }
    }
    let fail = |mut rows: Vec<String>, why: String| {
        rows.push(format!("antrenare mini: NU A RULAT: {}", why));
        rows
    };
    if ((no_oracle || layout.is_some() || mixed || fused || recompute) && !board_sim) {
        return alloc::vec![String::from(USAGE)];
    }
    if layout.is_some_and(|w| !matches!(w, "simpla" | "p" | "placi" | "placi-p")) {
        return alloc::vec![String::from(USAGE)];
    }
    #[cfg(not(feature = "test-gpu-sim"))]
    if board_sim {
        return fail(rows, String::from("--placa-sim exista doar in build-ul de simulare (test-gpu-sim); pe placa reala doar cu o comanda noua"));
    }

    // The data, checked as Kronos checks it at start-up.
    let dir = match dir {
        Some(d) => String::from(d.trim_end_matches('/')),
        None => match date_bucati::DIRS.iter().find(|d| crate::fs::size(&format!("{}/index.json", d)).is_ok()) {
            Some(d) => String::from(*d),
            None => return fail(rows, format!("niciun index.json in {} sau {}", date_bucati::DIRS[0], date_bucati::DIRS[1])),
        },
    };
    let ix = match date_bucati::read_index(&dir) {
        Ok(ix) => ix,
        Err(e) => return fail(rows, e),
    };
    let c = date_bucati::check(&ix, None);
    if !c.ok() {
        for (f, p) in &c.wrong {
            rows.push(format!("antrenare mini: GRESIT: {}: {}", f, p));
        }
        return fail(rows, format!("datele din {} nu trec verificarea lui Kronos ({} probleme)", dir, c.wrong.len()));
    }
    if !date_bucati::generator_matches_torch() {
        return fail(rows, String::from("generatorul nu da valorile PyTorch de referinta"));
    }
    let data = date_bucati::fingerprint(&ix);
    rows.push(format!("antrenare mini: datele {}: {} simboluri, verificate ca la Kronos, amprenta {}", dir, ix.total, data));

    // Fresh weights or a checkpoint.
    let mut st = match from {
        Some(path) => match from_checkpoint(path) {
            Ok(s) => {
                if lot.is_some_and(|(b, t)| (b, t) != (s.numar, s.context)) || vocab.is_some_and(|v| v != s.vocab) || samanta.is_some_and(|x| x != s.samanta) || lr.is_some_and(|x| x != s.lr) {
                    return fail(rows, format!("{}: --lot / --samanta / --lr / --vocabular altele decat in punctul de control (lot {} x {}, samanta {}, lr {}, vocabular {})", path, s.numar, s.context, s.samanta, s.lr, s.vocab));
                }
                rows.push(format!("antrenare mini: reluat din {}: dupa pasul {} (AdamW t = {}), lot {} x {}, samanta {}, lr {}", path, s.done, s.adam.t, s.numar, s.context, s.samanta, s.lr));
                s
            }
            Err(e) => return fail(rows, e),
        },
        None => {
            let (numar, context) = lot.unwrap_or((2, 32));
            let samanta = samanta.unwrap_or(0);
            let lr = lr.unwrap_or(1e-3);
            let vocab = vocab.unwrap_or(VOCAB);
            let a = arch(vocab, context);
            let params = initial(&a, samanta);
            let adam = AdamW::new(&params, lr, 0.9, 0.999, 1e-8, 0.1);
            Start { params, adam, done: 0, samanta, numar, context, vocab, lr }
        }
    };
    let a = arch(st.vocab, st.context);
    if let Err(e) = a.check_params(&st.params) {
        return fail(rows, format!("greutatile: {:?}", e));
    }
    let count: usize = st.params.iter().map(|p| p.len()).sum();
    // Kronos: one batch generator per training hour, seeded with `samanta` (first hour) or `samanta·1 000 003 + pasi_total`.
    let seed = date_bucati::batch_seed(st.samanta, st.done);
    rows.push(format!(
        "antrenare mini: modelul: vocabular {}, context {}, E {}, {} capete, {} straturi ({} greutati); lot {} x {}; AdamW lr {}, taiere la 1,0; loturile ca Kronos (generatorul cu {}); {}",
        a.vocab,
        a.ctx,
        a.n_emb,
        a.heads,
        a.layers,
        count,
        st.numar,
        st.context,
        st.lr,
        seed,
        match (board_sim, no_oracle) {
            (false, _) => "oracolul Cyber-GPU pe procesor (fara placa)",
            (true, false) => "pasul = lista placii (SIMULARE, fara placa reala); oracolul alaturi, pe aceleasi loturi",
            (true, true) => "pasul = lista placii (SIMULARE, fara placa reala); fara oracol",
        }
    ));
    #[cfg(feature = "test-gpu-sim")]
    let mut sim = if board_sim {
        let l = super::antrenare_sim::Layout::parse(layout.unwrap_or("simpla")).unwrap_or(super::antrenare_sim::Layout::Simple);
        rows.push(format!("antrenare mini: placa simulata: {}", l.describe()));
        if mixed {
            rows.push(format!(
                "antrenare mini: pasul mixt: toate inmultirile pe circuitele speciale (mm_tc, intrari f16, sume f32), scara erorii S = {}",
                nvidia_ga104::train_step::LOSS_SCALE
            ));
        }
        if fused && mixed {
            // P6-176: on the mixed step the GELU' glue is `mm_tc_gelu` (cyber-gpu `338dbc3`).
            rows.push(String::from(
                "antrenare mini: lipirea: ln_back_res (LayerNorm inapoi + rezidualul) si mm_tc_gelu (proj-dX + derivata GELU pe circuitele speciale) in pasul mixt, langa pasul mixt fara lipire pe o a doua placa simulata (asteptat: aceiasi biti)",
            ));
        } else if fused {
            rows.push(String::from(
                "antrenare mini: lipirea: ln_back_res (LayerNorm inapoi + rezidualul) si mm_train_gelu (proj-dX + derivata GELU) in pas, langa lista fara lipire pe o a doua placa simulata (asteptat: aceiasi biti)",
            ));
        }
        if recompute {
            rows.push(String::from(
                "antrenare mini: recalcularea: un singur set de bufere de strat, fiecare strat in afara de ultimul isi reface inainte-ul la intoarcere (8 lansari pe strat), langa lista fara recalculare pe o a doua placa simulata (asteptat: aceiasi biti, arena mai mica)",
            ));
        }
        match super::antrenare_sim::SimBoard::new(l, mixed, fused, recompute) {
            Ok(b) => Some(b),
            Err(e) => return fail(rows, format!("placa simulata: {}", e)),
        }
    } else {
        None
    };
    // P6-170: the plain list on its own simulated board, from the same start, for the bit-for-bit comparison.
    #[cfg(feature = "test-gpu-sim")]
    // P6-171: with `--recalcul` the twin keeps `--mixt` (same matmuls) and drops the recompute and the gluing.
    let mut twin = if fused || recompute {
        let l = super::antrenare_sim::Layout::parse(layout.unwrap_or("simpla")).unwrap_or(super::antrenare_sim::Layout::Simple);
        match super::antrenare_sim::SimBoard::new(l, mixed, false, false) {
            Ok(b) => Some((b, st.params.clone(), st.adam.clone())),
            Err(e) => return fail(rows, format!("placa simulata (fara lipire): {}", e)),
        }
    } else {
        None
    };
    // P6-170: steps whose loss, norm and weights are the plain list's bit for bit; launches per step (glued, plain).
    #[allow(unused_mut)]
    let mut fused_same = 0usize;
    #[allow(unused_mut)]
    let mut fused_launches = (0usize, 0usize);
    // P6-171: the arena of the plain list (the twin's), beside the one of the list under test.
    #[allow(unused_mut)]
    let mut twin_arena = 0u64;
    // The oracle's own copy, from the same start (only beside the simulated board).
    let mut oracle: Option<(Vec<Vec<f32>>, AdamW)> = (board_sim && !no_oracle).then(|| (st.params.clone(), st.adam.clone()));
    let (mut worst_loss, mut worst_w, mut worst_norm) = (0.0f64, 0.0f64, 0.0f64);
    // P6-166: the simulated board's own time (microseconds, all steps), for symbols per second.
    let mut board_us = 0u64;
    // P6-162: the arena the board's list needs (the figure that matters on the real board).
    #[allow(unused_mut)]
    let mut arena = 0u64;

    let mut g = Mt19937::new(seed);
    let mut losses: Vec<f32> = Vec::with_capacity(steps);
    let t_all = crate::time::since_boot_us();
    for k in 0..steps {
        let t0 = crate::time::since_boot_us();
        let r = date_bucati::positions(&mut g, ix.total, st.numar, st.context as u64)
            .and_then(|p| date_bucati::batch(&ix, &p, st.context as u64));
        let (x, y) = match r {
            Ok(b) => b,
            Err(e) => return fail(rows, format!("lotul pasului {}: {}", st.done + 1, e)),
        };
        if let Some(bad) = x.iter().chain(y.iter()).find(|&&s| s as usize >= st.vocab) {
            return fail(rows, format!("lotul pasului {}: simbolul {} e in afara vocabularului ({})", st.done + 1, bad, st.vocab));
        }
        let b = Batch { inputs: &x, targets: &y, batch: st.numar, len: st.context };
        let mut extra = String::new();
        #[cfg(feature = "test-gpu-sim")]
        let board_out = match sim.as_mut() {
            Some(board) => match board.step(&a, (st.numar, st.context), &x, &y, &mut st.params, &mut st.adam) {
                Ok(o) => {
                    arena = arena.max(o.arena);
                    let us = t0.zip(crate::time::since_boot_us()).map_or(0, |(p, q)| q.saturating_sub(p));
                    board_us += us;
                    Some((o.loss, o.norm, o.launches, o.programs, o.tc, us))
                }
                Err(e) => return fail(rows, format!("pasul {} pe placa simulata: {}", st.done + 1, e)),
            },
            None => None,
        };
        #[cfg(feature = "test-gpu-sim")]
        if let (Some((tb, tp, ta)), Some((loss, norm, n, ..))) = (twin.as_mut(), board_out) {
            let o = match tb.step(&a, (st.numar, st.context), &x, &y, tp, ta) {
                Ok(o) => o,
                Err(e) => return fail(rows, format!("pasul {} pe placa simulata fara lipire: {}", st.done + 1, e)),
            };
            let bits = |set: &[Vec<f32>]| set.iter().flatten().map(|v| v.to_bits()).collect::<Vec<u32>>();
            let w_diff = bits(&st.params).iter().zip(bits(tp)).filter(|(p, q)| **p != *q).count();
            let same = loss.to_bits() == o.loss.to_bits() && norm.to_bits() == o.norm.to_bits() && w_diff == 0;
            fused_same += usize::from(same);
            fused_launches = (n, o.launches);
            twin_arena = twin_arena.max(o.arena);
            rows.push(format!(
                "antrenare mini: {} pasul {}: {} lansari fata de {}; pierderea {:.6} / {:.6}, norma {:.6} / {:.6}, greutati diferite {} -> {}",
                what_twin(fused, recompute),
                st.done + 1,
                n,
                o.launches,
                loss,
                o.loss,
                norm,
                o.norm,
                w_diff,
                if same { "ACEIASI BITI" } else { "DIFERA" }
            ));
        }
        #[cfg(not(feature = "test-gpu-sim"))]
        let board_out: Option<(f32, f32, usize, usize, usize, u64)> = None;
        let (loss, norm) = match board_out {
            Some((loss, norm, n, progs, tc, us)) => {
                if !loss.is_finite() {
                    return fail(rows, format!("pasul {}: pierderea nu e un numar ({})", st.done + 1, loss));
                }
                extra = if tc > 0 {
                    format!(", placa simulata: {} lansari ({} pe mm_tc), {} programe + mm_tc", n, tc, progs)
                } else {
                    format!(", placa simulata: {} lansari, {} programe", n, progs)
                };
                if let Some((op, oa)) = oracle.as_mut() {
                    let (ol, mut og) = match train::loss_and_grad(&a, op, &b) {
                        Ok(r) => r,
                        Err(e) => return fail(rows, format!("pasul {} (oracolul): {:?}", st.done + 1, e)),
                    };
                    let on = train::clip_grad_norm(&mut og, 1.0);
                    if let Err(e) = oa.step(op, &og) {
                        return fail(rows, format!("pasul {} (oracolul): AdamW: {:?}", st.done + 1, e));
                    }
                    let dl = ((loss as f64 - ol as f64) / (ol as f64).abs().max(1e-12)).abs();
                    let dw = rel_dev(&st.params, op);
                    worst_loss = worst_loss.max(dl);
                    worst_w = worst_w.max(dw);
                    let dn = ((norm as f64 - on as f64) / (on as f64).abs().max(1e-12)).abs();
                    worst_norm = worst_norm.max(dn);
                    extra = format!("{}; oracolul: {:.4} (abaterea pierderii {:.1e}, a greutatilor {:.1e})", extra, ol, dl, dw);
                    if mixed {
                        // The line the note C-160_P7f asks for, one per step.
                        rows.push(format!(
                            "kt antrenare-mixt pas {} eroarea {:.6} oracol {:.6} norma {:.6} oracol_norma {:.6} abatere_norma {:.1e} greutati {:.1e} lansari {} mm_tc {} placa_us {}",
                            st.done + 1,
                            loss,
                            ol,
                            norm,
                            on,
                            dn,
                            dw,
                            n,
                            tc,
                            us
                        ));
                    }
                }
                (loss, norm)
            }
            None => {
                let (loss, mut grads) = match train::loss_and_grad(&a, &st.params, &b) {
                    Ok(r) => r,
                    Err(e) => return fail(rows, format!("pasul {}: {:?}", st.done + 1, e)),
                };
                if !loss.is_finite() {
                    return fail(rows, format!("pasul {}: pierderea nu e un numar ({})", st.done + 1, loss));
                }
                let norm = train::clip_grad_norm(&mut grads, 1.0);
                if let Err(e) = st.adam.step(&mut st.params, &grads) {
                    return fail(rows, format!("pasul {}: AdamW: {:?}", st.done + 1, e));
                }
                (loss, norm)
            }
        };
        st.done += 1;
        losses.push(loss);
        let ms = t0.zip(crate::time::since_boot_us()).map_or(0, |(p, q)| q.saturating_sub(p) / 1000);
        if steps <= 20 || k % (steps / 10).max(1) == 0 || k + 1 == steps {
            rows.push(format!(
                "antrenare mini: pasul {}: pierderea {:.4}, norma gradientului {:.4}, lotul {}, {} ms{}",
                st.done,
                loss,
                norm,
                date_bucati::batch_fingerprint(&x, &y),
                ms,
                extra
            ));
        }
    }
    let total_ms = t_all.zip(crate::time::since_boot_us()).map_or(0, |(p, q)| q.saturating_sub(p) / 1000);
    let w = WINDOW.min(losses.len() / 2).max(1);
    let (first, last) = (mean(&losses[..w]), mean(&losses[losses.len() - w..]));
    if from.is_none() {
        // A model that knows nothing guesses every symbol alike: loss ln(16 384) = 9.704.
        rows.push(format!("antrenare mini: pierderea la pornire {:.4} (ghicit la intamplare: ln {} = {:.4})", losses[0], st.vocab, ln(st.vocab as f64)));
    }
    if arena > 0 {
        let logits = 4 * (st.numar * st.context * st.vocab) as u64;
        rows.push(format!(
            "antrenare mini: arena placii: {} octeti ({}.{} MiB), din care logits + gradientul lor {}.{} MiB (vocabular {}, lot {} x {})",
            arena,
            arena >> 20,
            (arena & 0xf_ffff) * 10 >> 20,
            (2 * logits) >> 20,
            ((2 * logits) & 0xf_ffff) * 10 >> 20,
            st.vocab,
            st.numar,
            st.context
        ));
    }
    if losses.len() >= 2 && last < first {
        rows.push(format!(
            "antrenare mini: INVATA: pierderea medie a scazut de la {:.4} (primii {} pasi) la {:.4} (ultimii {}); {} pasi in {} ms",
            first, w, last, w, steps, total_ms
        ));
    } else {
        rows.push(format!(
            "antrenare mini: NU SCADE: pierderea medie {:.4} (primii {} pasi) -> {:.4} (ultimii {}); {} pasi in {} ms",
            first, w, last, w, steps, total_ms
        ));
    }
    if fused || recompute {
        let pass = fused_same == steps;
        let what = match (fused, recompute) {
            (true, false) if mixed => "lipirea in pasul mixt (ln_back_res + mm_tc_gelu) fata de pasul mixt fara lipire",
            (true, false) => "lipirea (ln_back_res + mm_train_gelu) fata de lista fara lipire",
            (false, _) => "recalcularea fata de lista fara recalculare",
            (true, true) => "lipirea + recalcularea fata de lista simpla",
        };
        if recompute && twin_arena > 0 {
            let mib = |b: u64| format!("{}.{}", b >> 20, (b & 0xf_ffff) * 10 >> 20);
            rows.push(format!(
                "antrenare mini: arena cu recalculare {} MiB fata de {} MiB fara (vocabular {}, lot {} x {})",
                mib(arena),
                mib(twin_arena),
                st.vocab,
                st.numar,
                st.context
            ));
        }
        rows.push(format!(
            "antrenare mini: {}: {} — {} din {} pasi bit cu bit (pierderea, norma, toate greutatile); {} lansari pe pas in loc de {}",
            what,
            if pass { "ACEIASI BITI" } else { "DIFERA" },
            fused_same,
            steps,
            fused_launches.0,
            fused_launches.1
        ));
    }
    if mixed && board_us > 0 {
        let sym = (st.numar * st.context * steps) as u64;
        rows.push(format!(
            "antrenare mini: pasul mixt pe placa simulata: {} simboluri in {} ms = {}.{} simboluri/s (SIMULARE in QEMU, nu viteza placii)",
            sym,
            board_us / 1000,
            sym * 1_000_000 / board_us,
            sym * 10_000_000 / board_us % 10
        ));
    }
    if oracle.is_some() && mixed {
        // The note C-160_P7f: f16 inputs move the weights ~1–2 % from the oracle in a few steps (normal, shown only);
        // judged on the loss (≤ 1e-3 relative) and the gradient norm (≤ 2e-3 relative).
        let same = worst_loss <= 1e-3 && worst_norm <= 2e-3;
        rows.push(format!(
            "antrenare mini: lista placii mixte (SIMULARE) fata de oracol: {} — cea mai mare abatere a pierderii {:.1e} (toleranta 1e-3), a normei {:.1e} (toleranta 2e-3); greutatile {:.1e} (doar afisat) in {} pasi",
            if same { "ACELEASI NUMERE (mixt)" } else { "DIFERA" },
            worst_loss,
            worst_norm,
            worst_w,
            steps
        ));
    } else if oracle.is_some() {
        // The simulated board's programs round as the board does (approximate units modelled correctly rounded); the
        // oracle in f32/f64 on the processor. Tolerance: the hub's for the golden step (loss 1e-3 relative, weights
        // 1e-3 of the largest weight).
        let same = worst_loss <= 1e-3 && worst_w <= 1e-3;
        rows.push(format!(
            "antrenare mini: lista placii (SIMULARE) fata de oracol: {} — cea mai mare abatere a pierderii {:.1e}, a greutatilor {:.1e} in {} pasi (toleranta 1e-3)",
            if same { "ACELEASI NUMERE" } else { "DIFERA" },
            worst_loss,
            worst_w,
            steps
        ));
    }
    if let Some(path) = save {
        let ck = to_checkpoint(&a, &st, &losses, &data);
        match punct_control::save(path, &ck) {
            Ok((n, sha)) => rows.push(format!(
                "antrenare mini: punctul de control {} scris cu golirea sigura ({} octeti, sha256 {}; greutati + starea AdamW, dupa pasul {}), recitit identic bit cu bit",
                path,
                n,
                &sha[..16],
                st.done
            )),
            Err(e) => rows.push(format!("antrenare mini: punctul de control: EROARE: {}", e)),
        }
    }
    rows
}

/// P6-170 / P6-171: the name of the twin comparison in the per-step rows.
#[allow(dead_code)]
fn what_twin(fused: bool, recompute: bool) -> &'static str {
    match (fused, recompute) {
        (true, false) => "lipirea",
        (false, _) => "recalcularea",
        (true, true) => "lipirea + recalcularea",
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// P6-261 (C-168 p.2, Adrian 27 Nov): #513's step on the board with Kronos's real data (`test-placa … --date-reale`).
// The start weights are #513's own (the golden step's `initiale/`, copied by Kronos onto the stick, S143), the batches
// are drawn from the real data with seed 1134 exactly as PyTorch drew them for oracle S141, AdamW lr 5e-5, and the
// first 10 steps are judged against S141's numbers (hub `integrare/kronos/ORACOL_DATE_REALE/`).
// ---------------------------------------------------------------------------------------------------------------------

/// P6-261: where the #513 start weights are read from (`E:\antrenare\pas_de_aur_513\` on the stick).
pub const REAL_513_DIR: &str = "/usb/antrenare/pas_de_aur_513";
/// P6-261: SHA-256 of #513's golden-step `reteta.json` (hub `integrare/kronos/PAS_DE_AUR.md`); its `fisiere` hold the
/// SHA-256 of every `initiale/<tensor>.f32`.
pub const REAL_513_RETETA_SHA256: &str = "ce4150b8825ee9c4467385d09fd01fa21d5617de5600a98f900f17514fe3d0a4";
/// P6-261: S141's batch seed (`torch.Generator().manual_seed(1134)`, never re-seeded between steps).
pub const REAL_SEED: u64 = 1134;
/// P6-261: S141's learning rate (AdamW, betas 0.9 / 0.999, eps 1e-8, weight decay 0.1, clipping at 1.0).
pub const REAL_LR: f64 = 5e-5;
/// P6-261: the whole string of Kronos's real data (27 chunks of #651's line), as S141 read it.
pub const REAL_TOTAL: u64 = 1_341_190_791;

/// P6-261: S141's window start positions (`loturi.i64`), steps 1 and 10, for batch 2 and batch 6.
pub const S141_POS_L2: [[u64; 2]; 2] = [[279_145_862, 518_214_093], [349_038_848, 311_586_698]];
pub const S141_POS_L6: [[u64; 6]; 2] = [
    [279_145_862, 518_214_093, 915_399_206, 352_686_366, 165_793_673, 1_052_688_074],
    [827_259_421, 577_202_571, 686_667_938, 1_242_539_425, 141_568_109, 1_173_008_144],
];

// P6-261: S141's (loss, gradient norm before clipping) on steps 1–10, from each run's `rezultat.json` (7 decimals).
pub const S141_L2_F32: [(f32, f32); 10] = [(1.0678667, 3.6899831), (0.5959122, 3.5857217), (1.4264183, 4.5876637), (0.8467280, 3.6507270), (1.3362308, 4.4231362), (2.6823983, 5.4591880), (2.4211724, 5.3960729), (1.1506605, 4.6883221), (1.8086476, 4.3971443), (1.1361495, 3.8986859)];
pub const S141_L6_F32: [(f32, f32); 10] = [(1.0106624, 2.1880777), (1.5823275, 2.5983753), (1.7407957, 2.7161884), (1.5395293, 2.5801136), (1.3127360, 2.5609803), (1.7563977, 2.8845179), (1.2398208, 2.2579005), (0.9854081, 2.1894217), (1.6435226, 2.4508343), (1.9417509, 2.8716474)];
pub const S141_L2_BF16: [(f32, f32); 10] = [(1.0678424, 3.6896188), (0.5963951, 3.5856006), (1.4264663, 4.5864458), (0.8474367, 3.6489942), (1.3369986, 4.4323411), (2.6835480, 5.4603543), (2.4208565, 5.3974271), (1.1502817, 4.6658287), (1.8083915, 4.3938999), (1.1357737, 3.8876646)];
pub const S141_L6_BF16: [(f32, f32); 10] = [(1.0107665, 2.1878641), (1.5829521, 2.6025033), (1.7412577, 2.7168643), (1.5396791, 2.5752683), (1.3118843, 2.5613229), (1.7562867, 2.8716738), (1.2395828, 2.2537894), (0.9852831, 2.1857972), (1.6430936, 2.4465814), (1.9415709, 2.8685601)];

// P6-301 (C-169 S4d, note C-169_S4d_pas-q8): Kronos's 8-bit oracle Q3 (S144, `integrare/kronos/ORACOL_Q8/S144_Q3_l2_f32/
// rezultat.json` in the hub): the same recipe as S141 (lot 2, seed 1134, lr 5e-5, F32, CPU), the 48 Linear on int8 (Q3).
pub const Q3_L2_F32: [(f32, f32); 10] = [(1.0788783, 3.7648909), (0.6073120, 3.6287000), (1.4349179, 4.6836758), (0.8574709, 3.8630967), (1.3456603, 4.4153118), (2.6808443, 5.4846444), (2.4259124, 5.3902092), (1.1517591, 4.5499682), (1.8174983, 4.4421172), (1.1374475, 3.9252255)];

/// P6-261: S141's F32 and bf16 tables for a batch (only 2 and 6 were measured).
pub fn s141_tables(numar: usize) -> Option<(&'static [(f32, f32); 10], &'static [(f32, f32); 10])> {
    match numar {
        2 => Some((&S141_L2_F32, &S141_L2_BF16)),
        6 => Some((&S141_L6_F32, &S141_L6_BF16)),
        _ => None,
    }
}

// P6-427: the safety-clock pushes while all batches were read first (P6-425) are gone with that read: the positions
// are drawn in about a second, and every step (which now reads its own batch) pushes the clock.

/// P6-409: the most steps `--date-reale` draws (`--pasi-513 N`, as `ciclu::TRAIN_513_STEPS_MAX`; P6-423: 4 000).
pub const REAL_STEPS_MAX: usize = super::ciclu::TRAIN_513_STEPS_MAX;

/// P6-409: steps 1-10 of a longer draw are S141's own (one generator, drawn in order), checked without data.
pub fn real_positions_long_self_test() -> bool {
    let short = real_positions(REAL_TOTAL, 6, 512, 10);
    let long = real_positions(REAL_TOTAL, 6, 512, 40);
    match (short, long) {
        (Ok(s), Ok(l)) => l.len() == 40 && l[..10] == s[..] && real_positions_match(6, &l[..10]) && l[10] != l[9],
        _ => false,
    }
}

/// P6-261: the window positions of `steps` steps of `numar` drawn as S141 drew them (one generator seeded 1134,
/// `torch.randint(total - context - 1, (numar,))` per step).
pub fn real_positions(total: u64, numar: usize, context: u64, steps: usize) -> Result<Vec<Vec<u64>>, String> {
    let mut g = Mt19937::new(REAL_SEED);
    (0..steps).map(|_| date_bucati::positions(&mut g, total, numar, context)).collect()
}

/// P6-261: steps 1 and 10 of [`real_positions`] on the real string against S141's `loturi.i64` (batch 2 and 6).
pub fn real_positions_match(numar: usize, pos: &[Vec<u64>]) -> bool {
    let want: [&[u64]; 2] = match numar {
        2 => [&S141_POS_L2[0], &S141_POS_L2[1]],
        6 => [&S141_POS_L6[0], &S141_POS_L6[1]],
        _ => return false,
    };
    pos.len() == 10 && pos[0] == want[0] && pos[9] == want[1]
}

/// P6-261: the check of the check (no data needed): the generator draws S141's positions for batch 2 and 6 on the real
/// string's length, and a wrong seed or a wrong length does not.
pub fn real_positions_self_test() -> bool {
    let ok = |numar: usize| real_positions(REAL_TOTAL, numar, 512, 10).is_ok_and(|p| real_positions_match(numar, &p));
    let wrong_total = real_positions(REAL_TOTAL - 1, 2, 512, 10).is_ok_and(|p| real_positions_match(2, &p));
    let wrong_seed = {
        let mut g = Mt19937::new(REAL_SEED + 1);
        let p: Vec<Vec<u64>> = (0..10).filter_map(|_| date_bucati::positions(&mut g, REAL_TOTAL, 2, 512).ok()).collect();
        real_positions_match(2, &p)
    };
    date_bucati::generator_matches_torch() && ok(2) && ok(6) && !wrong_total && !wrong_seed && !real_positions_match(4, &[])
}

/// P6-261: the batches of `--date-reale`: Kronos's data (checked as Kronos checks it), S141's positions (steps 1 and 10
/// checked against `loturi.i64` before anything is used), the windows read across chunks. Only batch 2 or 6 × 512.
pub fn real_batches_513(numar: usize, context: usize, steps: usize) -> Result<Loturi513, String> {
    // P6-409 (`--pasi-513 N`): more than 10 steps go on with the same generator after S141's 10 (steps 1-10 unchanged).
    if s141_tables(numar).is_none() || context != 512 || !(10..=REAL_STEPS_MAX).contains(&steps) {
        return Err(format!("--date-reale: oracolul S141 are doar lot 2 sau 6 x 512, 10-{} pasi (cerut {} x {}, {} pasi)", REAL_STEPS_MAX, numar, context, steps));
    }
    let dir = date_bucati::DIRS
        .iter()
        .find(|d| crate::fs::size(&format!("{}/index.json", d)).is_ok())
        .ok_or_else(|| format!("--date-reale: LIPSESC DATELE: nu exista {}/index.json sau {}/index.json", date_bucati::DIRS[0], date_bucati::DIRS[1]))?;
    let ix = date_bucati::read_index(dir)?;
    if ix.total != REAL_TOTAL {
        return Err(format!("--date-reale: {} are {} simboluri, nu {} (datele lui S141)", dir, ix.total, REAL_TOTAL));
    }
    let c = date_bucati::check(&ix, None);
    if !c.ok() {
        return Err(format!("--date-reale: datele din {} nu trec verificarea lui Kronos ({} probleme)", dir, c.wrong.len()));
    }
    if !date_bucati::generator_matches_torch() {
        return Err(String::from("--date-reale: generatorul nu da valorile PyTorch de referinta"));
    }
    // P6-427 (C191-7 step 4, a night): only the positions are drawn here (~29 MB at 600 000 steps of lot 6); every batch
    // is read from the disk when its step is prepared, while the board works the step before (P6-425 read them all
    // here first: ~2.5 GB in RAM at 100 000 steps, ~15 GB for a night, and all of them again on a resume).
    let t0 = crate::time::uptime_ms().unwrap_or(0);
    let pos = real_positions(ix.total, numar, context as u64, steps)?;
    if !real_positions_match(numar, &pos[..10]) {
        return Err(format!("--date-reale: pozitiile trase (pasul 1 {:?}) nu sunt cele din loturi.i64 al lui S141", pos[0]));
    }
    let draw_ms = crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0);
    let source = format!(
        "datele reale ale lui Kronos din {} ({} simboluri, verificate ca la Kronos, amprenta {}; samanta 1134 ca S141, pozitiile pasilor 1 si 10 = loturi.i64; pozitiile celor {} pasi trase in {} ms, loturile citite pe rand, cate unul inaintea fiecarui pas, P6-427)",
        dir, ix.total, date_bucati::fingerprint(&ix), steps, draw_ms
    );
    let flat: Vec<u64> = pos.into_iter().flatten().collect();
    let l = Loturi513::pe_disc(source, ix, flat, numar, context as u64)?;
    // The first batch read now: a disk that cannot give it stops the row before anything is sent.
    l.get(0).map_err(|e| format!("--date-reale: lotul pasului 1: {}", e))?;
    Ok(l)
}

// ---------------------------------------------------------------------------------------------------------------------
// P6-435 b (C-197, centre note 11 Dec 10:55 (B)): #513's long run started from the Kronos package's `start_f32.kgr`
// (the weights before Kronos's first step, initialised on the board by Kronos: `S171_A_t152_s1163_start`, hub
// `integrare/kronos/PACHET_OS.md`) instead of #513's golden-step weights — the start K1 compares with (`S171_A_t152`).
// ---------------------------------------------------------------------------------------------------------------------

/// P6-435 b: the Kronos start package on the OS's own disk (`CYBERDATE`), the same folder `--rata-kronos` reads.
pub const PACHET_513_DIR: &str = "/disk/antrenare/pachet";

/// P6-554: the start a run began from: the SHA-256 (lower-case hex) of its `start_f32.kgr` and that file's keys.
pub struct StartKeys {
    pub sha: String,
    pub keys: Vec<(String, gpu_compute::kgr1::OwnedValue)>,
}

/// P6-435 b: the start weights of a KGR1 F32 start file for `a`: the file's SHA-256 = `want_sha` (its `SHA256SUMS`
/// line), `arhitectura` `kronos_gpt`, `fel` `f32`, the keys of Kronos's way back, the shape keys = `a`, then every tensor
/// by name and shape in `a`'s order (`kgr1::params_for`), all numbers finite. Returns the weights, the file's `sursa` and
/// (P6-554) its keys with its SHA-256, for the model the run writes.
pub fn start_params_513(a: &Arch, file: &[u8], want_sha: &str) -> Result<(Vec<Vec<f32>>, String, StartKeys), String> {
    use gpu_compute::kgr1::{self, OwnedValue};
    let sha = super::antrenare::sha256_hex(file);
    if !sha.eq_ignore_ascii_case(want_sha) {
        return Err(format!("start_f32.kgr: SHA-256 {}... nu e cel din SHA256SUMS ({}...)", &sha[..16], want_sha.get(..16).unwrap_or(want_sha)));
    }
    let keys = kgr1::read_keys(file).map_err(|e| format!("start_f32.kgr: {}", e))?;
    let get = |k: &str| keys.iter().find(|(n, _)| n == k).map(|(_, v)| v);
    let text_is = |k: &str, want: &str| matches!(get(k), Some(OwnedValue::Text(t)) if t == want);
    if !text_is("arhitectura", "kronos_gpt") || !text_is("fel", "f32") {
        return Err(String::from("start_f32.kgr: nu e un model kronos_gpt F32"));
    }
    for k in kgr1::KRONOS_BACK_KEYS {
        if !matches!(get(k), Some(OwnedValue::Text(_))) {
            return Err(format!("start_f32.kgr: lipseste cheia {}", k));
        }
    }
    for (k, want) in [("n_straturi", a.layers), ("n_capete", a.heads), ("n_emb", a.n_emb), ("context", a.ctx), ("vocabular", a.vocab)] {
        if get(k) != Some(&OwnedValue::Int(want as i64)) {
            return Err(format!("start_f32.kgr: {} nu e al modelului ({})", k, want));
        }
    }
    let params = kgr1::params_for(a, kgr1::read_f32(file).map_err(|e| format!("start_f32.kgr: {}", e))?).map_err(|e| format!("start_f32.kgr: {}", e))?;
    if params.iter().flatten().any(|x| !x.is_finite()) {
        return Err(String::from("start_f32.kgr: are valori care nu sunt numere"));
    }
    let sursa = match get("sursa") {
        Some(OwnedValue::Text(t)) => t.chars().take(80).collect(),
        _ => String::from("?"),
    };
    Ok((params, sursa, StartKeys { sha, keys }))
}

/// P6-435 b: the start of the package in [`PACHET_513_DIR`] for `a` (on the board: #513): `SHA256SUMS` lists
/// `reteta.json` and `start_f32.kgr`, both match it, the recipe's model = `a`, then [`start_params_513`]. The window list
/// is not read here (P6-435 c). Returns the weights, a line saying what was read and the start's keys (P6-554).
pub fn package_start_513(a: &Arch) -> Result<(Vec<Vec<f32>>, String, StartKeys), String> {
    use super::antrenare_pachet as pk;
    let d = PACHET_513_DIR;
    let read = |n: &str| -> Result<Vec<u8>, String> {
        let p = format!("{}/{}", d, n);
        crate::fs::read_all(&p).map_err(|e| format!("--start-pachet: LIPSESTE PACHETUL: nu pot citi {} ({}; pachetul Kronos `S171_A_t152_s1163_start` copiat in {})", p, e.message(), d))
    };
    let sums_b = read("SHA256SUMS")?;
    let list = pk::sums(core::str::from_utf8(&sums_b).map_err(|_| String::from("--start-pachet: SHA256SUMS nu e text"))?).map_err(|e| format!("--start-pachet: {}", e))?;
    let want = |n: &str| list.iter().find(|(_, x)| x == n).map(|(h, _)| h.clone()).ok_or_else(|| format!("--start-pachet: {} lipseste din SHA256SUMS", n));
    let (want_r, want_s) = (want("reteta.json")?, want("start_f32.kgr")?);
    let r = read("reteta.json")?;
    if super::antrenare::sha256_hex(&r) != want_r {
        return Err(String::from("--start-pachet: reteta.json: SHA-256 nu e cel din SHA256SUMS"));
    }
    let json = core::str::from_utf8(&r).map_err(|_| String::from("--start-pachet: reteta.json nu e text UTF-8"))?;
    let k = gpu_compute::run_loop::KronosArgs::from_command(super::antrenare_reteta::comanda_windows(json)?).map_err(|e| format!("--start-pachet: reteta.json: {}", e))?;
    if (k.straturi, k.capete, k.n_emb, k.context) != (a.layers as u64, a.heads as u64, a.n_emb as u64, a.ctx as u64) {
        return Err(format!(
            "--start-pachet: modelul retetei ({} straturi, {} capete, E {}, context {}) nu e cel de pe placa ({} straturi, {} capete, E {}, context {})",
            k.straturi, k.capete, k.n_emb, k.context, a.layers, a.heads, a.n_emb, a.ctx
        ));
    }
    let file = read("start_f32.kgr")?;
    let bytes = file.len();
    let (params, sursa, keys) = start_params_513(a, &file, &want_s).map_err(|e| format!("--start-pachet: {}", e))?;
    drop(file);
    let line = format!(
        "startul din pachetul Kronos {} (--start-pachet, P6-435 b): reteta {} (SHA-256 = SHA256SUMS), start_f32.kgr {} octeti, SHA-256 {}... = SHA256SUMS, kronos_gpt F32, {} tensori = forma retetei ({} straturi{}), sursa „{}”; in locul greutatilor #513 de pe stick",
        d, k.reteta, bytes, &want_s[..16], params.len(), a.layers, if a.layers == 12 { ", #513" } else { "" }, sursa
    );
    Ok((params, line, keys))
}

/// P6-605 (C-210 brațul B, `DRUMUL-B.md` L2): the layers a package run may have on the board — #513's 12, or the 16 of
/// the model Kronos grows in Windows (drumul W). Above 16 x 768 a run needs Adrian's "da" (C-205), so it is refused here.
pub const RECIPE_LAYERS_513: [usize; 2] = [12, 16];

/// C-216 (e25-drum24, `DRUM-24.md` pasul 2): the layers a package run may have ONLY on a probe row (a long run of at most
/// `gpu_tur::TRAIN_513_PROBE_MAX` steps: its checkpoints in `punct-proba.ck`, no model at its end) — 20 and 24 x 768,
/// the shapes that fit the board on paper at lot 3 x 8 (C-215). On any other row they are refused as before, with the
/// same words: a real training above 16 x 768 stays Adrian's "da" (C-205).
pub const RECIPE_LAYERS_513_PROBE: [usize; 2] = [20, 24];

/// P6-605 (L2): the board's model for a package run, from the recipe's `comanda_windows`: `base` (#513) with the
/// recipe's layers, when its heads, E and context are `base`'s and its layers are in [`RECIPE_LAYERS_513`]; any other
/// shape is refused by name (nothing is mapped or sent). C-216: `probe` = the row is a probe (the caller's one rule,
/// the same that picks `punct-proba.ck`); only then the layers of [`RECIPE_LAYERS_513_PROBE`] are taken too.
pub fn recipe_arch_513(json: &str, base: &Arch, probe: bool) -> Result<Arch, String> {
    let k = gpu_compute::run_loop::KronosArgs::from_command(super::antrenare_reteta::comanda_windows(json)?).map_err(|e| format!("reteta.json: {}", e))?;
    if (k.capete, k.n_emb, k.context) != (base.heads as u64, base.n_emb as u64, base.ctx as u64) {
        return Err(format!(
            "modelul retetei ({} straturi, {} capete, E {}, context {}) nu are capetele, E si contextul celui de pe placa ({} capete, E {}, context {})",
            k.straturi, k.capete, k.n_emb, k.context, base.heads, base.n_emb, base.ctx
        ));
    }
    let layers = k.straturi as usize;
    if !RECIPE_LAYERS_513.contains(&layers) && !(probe && RECIPE_LAYERS_513_PROBE.contains(&layers)) {
        // The words of a row that is not a probe are the old ones, to the letter (C-216).
        return Err(format!(
            "modelul retetei are {} straturi; pe placa doar {} sau {} (peste 16 x {} cere „da”-ul lui Adrian, C-205){}",
            layers, RECIPE_LAYERS_513[0], RECIPE_LAYERS_513[1], base.n_emb,
            if probe { format!("; intr-o proba si {} sau {} (C-216)", RECIPE_LAYERS_513_PROBE[0], RECIPE_LAYERS_513_PROBE[1]) } else { String::new() }
        ));
    }
    Ok(Arch { layers, ..*base })
}

/// P6-605 (L2): the board's model of the package in [`PACHET_513_DIR`]: `reteta.json` checked against `SHA256SUMS`, then
/// [`recipe_arch_513`]. Read before anything is planned, so the arena, the start, the checkpoints and the model take it.
/// C-216: `probe` as in [`recipe_arch_513`]; a probe shape says so in its line.
pub fn package_arch_513(base: &Arch, probe: bool) -> Result<(Arch, String), String> {
    use super::antrenare_pachet as pk;
    let d = PACHET_513_DIR;
    let read = |n: &str| -> Result<Vec<u8>, String> {
        let p = format!("{}/{}", d, n);
        crate::fs::read_all(&p).map_err(|e| format!("--start-pachet: LIPSESTE PACHETUL: nu pot citi {} ({})", p, e.message()))
    };
    let sums_b = read("SHA256SUMS")?;
    let list = pk::sums(core::str::from_utf8(&sums_b).map_err(|_| String::from("--start-pachet: SHA256SUMS nu e text"))?).map_err(|e| format!("--start-pachet: {}", e))?;
    let want = list.iter().find(|(_, x)| x == "reteta.json").map(|(h, _)| h.clone()).ok_or_else(|| String::from("--start-pachet: reteta.json lipseste din SHA256SUMS"))?;
    let r = read("reteta.json")?;
    if super::antrenare::sha256_hex(&r) != want {
        return Err(String::from("--start-pachet: reteta.json: SHA-256 nu e cel din SHA256SUMS"));
    }
    let json = core::str::from_utf8(&r).map_err(|_| String::from("--start-pachet: reteta.json nu e text UTF-8"))?;
    let a = recipe_arch_513(json, base, probe).map_err(|e| format!("--start-pachet: {}", e))?;
    let line = format!(
        "forma din reteta pachetului (L2, P6-605): {} straturi x E {}, {} capete, context {}{}",
        a.layers, a.n_emb, a.heads, a.ctx,
        if a.layers == base.layers {
            " = forma #513"
        } else if RECIPE_LAYERS_513_PROBE.contains(&a.layers) {
            " — DOAR PROBA (C-216): forma peste 16 x 768 primita doar pe un rand-proba; punctele doar in punct-proba.ck, niciun model la capat"
        } else {
            " (modelul marit de Kronos in Windows)"
        }
    );
    Ok((a, line))
}

/// P6-605 (L2), SIMULARE: [`recipe_arch_513`] on recipes made here — 12 and 16 layers taken, 20 layers, other heads and
/// another context refused. `Ok(line)` when every answer is the expected one.
pub fn recipe_arch_513_self_test() -> Result<String, String> {
    let base = train::M513;
    let json = |opts: &str| format!("{{\"reteta\": 0, \"comanda_windows\": \"python laborator_date.py --reteta 0 {}\"}}", opts);
    let l12 = recipe_arch_513(&json(""), &base, false).map(|a| a.layers);
    let l16 = recipe_arch_513(&json("--straturi 16"), &base, false).map(|a| a.layers);
    let refused = [
        recipe_arch_513(&json("--straturi 20"), &base, false).is_err(),
        recipe_arch_513(&json("--straturi 16 --capete 8"), &base, false).is_err(),
        recipe_arch_513(&json("--context 256"), &base, false).is_err(),
    ];
    if l12 == Ok(12) && l16 == Ok(16) && refused.iter().all(|x| *x) {
        Ok(String::from("forma din reteta (L2, P6-605, SIMULARE): 12 straturi -> 12, --straturi 16 -> 16; refuzate: 20 de straturi, alte capete, alt context: MERGE"))
    } else {
        Err(format!("forma din reteta (L2, P6-605, SIMULARE): GRESIT (12 -> {:?}, 16 -> {:?}, refuzate {:?})", l12, l16, refused))
    }
}

/// C-216 (e25-drum24), SIMULARE: the probe row's shapes — with `probe` 12, 16, 20 and 24 layers taken, 28 refused; without
/// it 20 and 24 refused with the old words, to the letter; other heads refused on a probe too. `Ok(line)` when every answer
/// is the expected one.
pub fn recipe_arch_513_probe_self_test() -> Result<String, String> {
    let base = train::M513;
    let json = |opts: &str| format!("{{\"reteta\": 0, \"comanda_windows\": \"python laborator_date.py --reteta 0 {}\"}}", opts);
    let l = |n: usize, probe: bool| recipe_arch_513(&json(&format!("--straturi {}", n)), &base, probe).map(|a| a.layers);
    let old = |n: usize| format!("modelul retetei are {} straturi; pe placa doar 12 sau 16 (peste 16 x 768 cere „da”-ul lui Adrian, C-205)", n);
    let taken = [l(12, true) == Ok(12), l(16, true) == Ok(16), l(20, true) == Ok(20), l(24, true) == Ok(24)];
    let refused = [
        l(20, false) == Err(old(20)),
        l(24, false) == Err(old(24)),
        l(28, false) == Err(old(28)),
        l(28, true) == Err(format!("{}; intr-o proba si 20 sau 24 (C-216)", old(28))),
        l(32, true).is_err(),
        recipe_arch_513(&json("--straturi 24 --capete 8"), &base, true).is_err(),
        recipe_arch_513(&json("--straturi 24 --context 256"), &base, true).is_err(),
    ];
    if taken.iter().all(|x| *x) && refused.iter().all(|x| *x) {
        Ok(String::from("forma din reteta pe un rand-proba (C-216, SIMULARE): in proba 12, 16, 20, 24 straturi primite, 28 si 32 refuzate; fara proba 20, 24 si 28 refuzate cu textul vechi; alte capete, alt context refuzate si in proba: MERGE"))
    } else {
        Err(format!("forma din reteta pe un rand-proba (C-216, SIMULARE): GRESIT (primite {:?}, refuzate {:?})", taken, refused))
    }
}

/// P6-435 b (SIMULARE): the start file of the small model made in memory as Kronos's (`start_f32.kgr`: the weights of
/// seed 1163, the keys of the way back), read through [`start_params_513`] with its own SHA-256; checked first that a
/// wrong sum, another shape and a missing key are refused, and that the weights read are the file's, bit for bit.
pub fn sim_package_start_513(a: &Arch) -> Result<(Vec<Vec<f32>>, String, StartKeys), String> {
    use gpu_compute::card::KeyValue;
    use gpu_compute::kgr1;
    let make = |arch: &Arch, back: bool| -> Result<Vec<u8>, String> {
        let mut keys = kgr1::kronos_f32_keys(arch, "start (proba start513-sim)", None);
        if back {
            keys.push(("kronos.setari", KeyValue::Text("{\"proba\": \"start513-sim\"}")));
            keys.push(("kronos.vocabular", KeyValue::Text("{}")));
            keys.push(("kronos.ordine", KeyValue::Text("[]")));
        }
        kgr1::write_f32(arch, &keys, &initial(arch, 1163)).map_err(|e| format!("startul KGR1: {:?}", e))
    };
    let file = make(a, true)?;
    let sha = super::antrenare::sha256_hex(&file);
    let other = Arch { layers: a.layers + 1, ..*a };
    let other_file = make(&other, true)?;
    let refused = [
        start_params_513(a, &file, &"0".repeat(64)).is_err(),
        start_params_513(a, &other_file, &super::antrenare::sha256_hex(&other_file)).is_err(),
        { let f = make(a, false)?; start_params_513(a, &f, &super::antrenare::sha256_hex(&f)).is_err() },
    ];
    if !refused.iter().all(|x| *x) {
        return Err(format!("--start-pachet (SIMULARE): un start gresit a fost primit (suma gresita / alta forma / fara cheile drumului inapoi refuzate: {:?})", refused));
    }
    let (params, sursa, start) = start_params_513(a, &file, &sha)?;
    let want = initial(a, 1163);
    let same = params.iter().flatten().zip(want.iter().flatten()).all(|(x, y)| x.to_bits() == y.to_bits());
    let other_start = params.iter().flatten().zip(initial(a, 0).iter().flatten()).any(|(x, y)| x.to_bits() != y.to_bits());
    if !same || !other_start {
        return Err(String::from("--start-pachet (SIMULARE): greutatile citite nu sunt cele din fisier"));
    }
    let line = format!(
        "startul din pachetul Kronos (--start-pachet, P6-435 b; SIMULARE: start_f32.kgr facut in memorie, samanta 1163): {} octeti, SHA-256 {}..., {} tensori kronos_gpt F32, sursa „{}”, citit: ACEIASI BITI (altul decat startul obisnuit); refuzate: suma gresita, alta forma, fara cheile drumului inapoi",
        file.len(), &sha[..16], params.len(), sursa
    );
    Ok((params, line, start))
}

// ---------------------------------------------------------------------------------------------------------------------
// P6-435 c (C-197, centre note 11 Dec 10:55 (B)): #513's long run on the windows of the Kronos package's `ferestre.bin`
// (KFE1, hub `integrare/kronos/PACHET_OS.md`; parsed by Cyber-GPU's `gpu_compute::kfe1`) instead of a generator's draw.
// Kronos's answer (hub `jurnal/kronos.md`, 11 Dec 17:15; `stare/kronos.md`): the W2 data the windows point into = the
// data on `CYBERDATE` when its `index.json` has the SHA-256 below.
// ---------------------------------------------------------------------------------------------------------------------

/// P6-435 c: the SHA-256 of W2's `index.json` (Kronos, 11 Dec 17:15; hub `integrare/kronos/FISA_ANTRENARE.md`).
pub const W2_INDEX_SHA256: &str = "792e69dde8408f79d10e4b10b9bfb9ec932953b72e25112fada780b71362be29";

/// P6-519: where the windows of `steps` steps start, in the list's order (window i = (step × adunare + micro) × lot + j),
/// the same in both phases; `window` = the symbols read from each start (context + 1 in tokens, context + K in patches).
/// The bool: the run's shape is the list's (false = its batches split in smaller ones). Refused: another shape, fewer
/// steps than asked, a window that does not fit in the `total` symbols.
pub fn window_starts_513(w: &gpu_compute::kfe1::Windows, total: u64, numar: usize, context: usize, per_step: usize, steps: usize, window: u64) -> Result<(Vec<u64>, bool), String> {
    // P6-447 (PLAN-OS 1.4): Kronos's step (lot 12 x adunare 2) may also run as smaller batches of the same windows, in
    // the same order (lot 6 x 4: windows 0-5, 6-11, 12-17, 18-23 of the step; the mean over the 24 is the same step).
    let same = (w.batch as usize, w.accumulation as usize) == (numar, per_step);
    let split = numar > 0 && per_step > 1 && w.batch as usize % numar == 0 && w.batch as usize * w.accumulation as usize == numar * per_step;
    if !(same || split) || w.context as usize != context {
        return Err(format!(
            "ferestre.bin are lot {} x adunare {} x context {}, rularea are lot {} x {} lot(uri) pe pas x context {} (cere `--lot-513 {}`{})",
            w.batch, w.accumulation, w.context, numar, per_step, context, w.batch, if w.accumulation == 2 { ", `--pas-q8-adunare-2` si `--adunare-loturi` (sau `--lot-513 6` cu `--adunare-loturi-4`)" } else { "" }
        ));
    }
    if steps as u64 > w.steps {
        return Err(format!("ferestre.bin are {} pasi, rularea cere {}", w.steps, steps));
    }
    let n = steps * per_step * numar;
    let mut pos = Vec::with_capacity(n);
    for i in 0..n {
        let s = w.start(i).ok_or_else(|| format!("ferestre.bin: fereastra {} lipseste", i))? as u64;
        if s + window > total {
            return Err(format!("ferestre.bin: fereastra {} (pasul {}) incepe la {} si iese din sirul de {} simboluri", i, i / (per_step * numar) + 1, s, total));
        }
        pos.push(s);
    }
    Ok((pos, same))
}

/// P6-435 c: the token batches of `steps` steps (`per_step` micro-batches of `numar` windows each) from a window list over
/// the data `ix`, in the list's order. `k` = the K the run expects: 1 for a recipe without a patch phase; P6-519: the
/// list's own K for the token phase that follows the patches (same starts, the index goes on). Refused: another K, and
/// all that [`window_starts_513`] refuses. Returns batches drawn one step at a time from the disk.
#[allow(clippy::too_many_arguments)]
pub fn windows_batches_513(w: &gpu_compute::kfe1::Windows, ix: date_bucati::Index, numar: usize, context: usize, per_step: usize, steps: usize, what: &str, k: u32) -> Result<Loturi513, String> {
    if w.k != k {
        return Err(if k == 1 {
            format!("ferestre.bin are K = {} (faza pe bucati, ferestre de {}); pe placa faza pe bucati nu exista: doar pachetele fara bucati (S181)", w.k, context as u32 + w.k)
        } else {
            format!("ferestre.bin are K = {}, rularea cere K = {}", w.k, k)
        });
    }
    let (pos, same) = window_starts_513(w, ix.total, numar, context, per_step, steps, context as u64 + 1)?;
    let n = pos.len();
    let counts = w.group_counts(steps as u64);
    let mut groups = String::new();
    for (k, c) in counts.iter().enumerate().filter(|(_, c)| **c > 0) {
        if !groups.is_empty() {
            groups.push_str(", ");
        }
        groups.push_str(&format!("{} {}", w.groups.get(k).map(String::as_str).unwrap_or("fara grupa"), c));
    }
    let source = format!(
        "{} ({} simboluri, amprenta {}); ferestrele din ferestre.bin (P6-435 c): {} ferestre pentru {} pasi x {} x {}, in ordinea buclei din Windows (grupele: {}){}; loturile citite pe rand, cate unul inaintea fiecarui pas",
        what, ix.total, date_bucati::fingerprint(&ix), n, steps, per_step, numar, groups,
        if same { String::new() } else { format!("; lotul lui Kronos {} x adunare {} impartit in {} loturi de {} (aceleasi {} ferestre pe pas, in aceeasi ordine; P6-447)", w.batch, w.accumulation, per_step, numar, numar * per_step) }
    );
    let l = Loturi513::pe_disc(source, ix, pos, numar, context as u64)?;
    // The first batch read now: a disk that cannot give it stops the row before anything is sent.
    l.batch(0).map_err(|e| format!("lotul pasului 1: {}", e))?;
    Ok(l)
}

/// P6-435 c: the data the windows point into: the first data folder, its `index.json` = W2's ([`W2_INDEX_SHA256`]) when
/// `w2` (the board), then checked as Kronos checks it (every chunk's SHA-256).
pub fn windows_data_513(w2: bool) -> Result<(date_bucati::Index, String), String> {
    let dir = date_bucati::DIRS
        .iter()
        .find(|d| crate::fs::size(&format!("{}/index.json", d)).is_ok())
        .ok_or_else(|| format!("LIPSESC DATELE: nu exista {}/index.json sau {}/index.json", date_bucati::DIRS[0], date_bucati::DIRS[1]))?;
    let ib = crate::fs::read_all(&format!("{}/index.json", dir)).map_err(|e| format!("nu pot citi {}/index.json: {}", dir, e.message()))?;
    let isha = super::antrenare::sha256_hex(&ib);
    if w2 && isha != W2_INDEX_SHA256 {
        return Err(format!("datele din {} nu sunt W2 ale lui Kronos: index.json SHA-256 {}..., astept {}... (raspunsul Kronos 11 dec 17:15)", dir, &isha[..16], &W2_INDEX_SHA256[..16]));
    }
    let ix = date_bucati::read_index(dir)?;
    let c = date_bucati::check(&ix, None);
    if !c.ok() {
        return Err(format!("datele din {} nu trec verificarea lui Kronos ({} probleme)", dir, c.wrong.len()));
    }
    Ok((ix, format!("datele din {} (index.json SHA-256 {}...{}, verificate ca la Kronos)", dir, &isha[..16], if w2 { " = W2" } else { "" })))
}

/// P6-581 (K-C1, C-205 p. 2; Kronos's answer: one mixed sequence, hub `integrare/kronos/ANTRENARI_OS.md` § K-C1): the
/// data a package's windows point into. When the package's `SHA256SUMS` lists `index.json`, the package brings its own
/// sequence: that `index.json` (its SHA-256 = the line in `SHA256SUMS`) is the index, each chunk read from the package
/// folder when it is there (the new ones, copied by `antrenare copiaza-pachet`), otherwise from the data folders
/// ([`date_bucati::DIRS`]: W2's chunks, already on the disk), then the whole sequence checked as Kronos checks it. W2's own
/// `index.json` is neither read nor changed. Without `index.json` in `SHA256SUMS`: the data folder, W2 when `w2` (as before).
pub fn package_data_513(dir: &str, w2: bool) -> Result<(date_bucati::Index, String), String> {
    use super::antrenare_pachet as pk;
    let sums_b = crate::fs::read_all(&format!("{}/SHA256SUMS", dir)).map_err(|e| format!("nu pot citi {}/SHA256SUMS: {}", dir, e.message()))?;
    let list = pk::sums(core::str::from_utf8(&sums_b).map_err(|_| String::from("SHA256SUMS nu e text"))?)?;
    let Some((want, _)) = list.iter().find(|(_, n)| n == "index.json") else {
        return windows_data_513(w2);
    };
    let ib = crate::fs::read_all(&format!("{}/index.json", dir)).map_err(|e| format!("sirul pachetului: nu pot citi {}/index.json: {}", dir, e.message()))?;
    let isha = super::antrenare::sha256_hex(&ib);
    if &isha != want {
        return Err(format!("sirul pachetului: {}/index.json: SHA-256 {}... nu e cel din SHA256SUMS ({}...)", dir, &isha[..16], want.get(..16).unwrap_or(want)));
    }
    let ix = date_bucati::read_index_in(dir, &date_bucati::DIRS).map_err(|e| format!("sirul pachetului: {}", e))?;
    let c = date_bucati::check(&ix, None);
    if !c.ok() {
        let (f, why) = &c.wrong[0];
        return Err(format!("sirul pachetului din {} nu trece verificarea lui Kronos ({} probleme; prima: {}: {})", dir, c.wrong.len(), f, why));
    }
    let here = ix.chunks.iter().filter(|c| c.path.starts_with(dir) && c.path[dir.len()..].starts_with('/')).count();
    let mut elsewhere: Vec<&str> = Vec::new();
    for c in &ix.chunks {
        if let Some(d) = date_bucati::DIRS.iter().find(|d| c.path.starts_with(*d) && c.path[d.len()..].starts_with('/')) {
            if !elsewhere.contains(d) {
                elsewhere.push(d);
            }
        }
    }
    let line = format!(
        "sirul pachetului (P6-581): {}/index.json SHA-256 {}... = SHA256SUMS, {} bucati ({} langa pachet, {} din {}), {} simboluri, sha256_tot {}..., verificate ca la Kronos; index.json din dosarul de date neatins",
        dir, &isha[..16], ix.chunks.len(), here, ix.chunks.len() - here, if elsewhere.is_empty() { String::from("-") } else { elsewhere.join(", ") }, ix.total, ix.sha256_tot.get(..16).unwrap_or("?")
    );
    Ok((ix, line))
}

/// P6-599 (K5, e25-revizie-motor; Cyber-GPU `ckpt_guard::with_data`): the data fingerprint of a package run: the SHA-256 of
/// `ferestre.bin` as `dir/SHA256SUMS` lists it (the loaders have already checked the file against that line) and the SHA-256
/// of the `index.json` the windows point into (`ix.dir`: the package's own sequence, or the data folder's).
pub fn data_fingerprint_513(dir: &str, ix: &date_bucati::Index) -> Result<(String, String), String> {
    use super::antrenare_pachet as pk;
    let sums_b = crate::fs::read_all(&format!("{}/SHA256SUMS", dir)).map_err(|e| format!("amprenta datelor: nu pot citi {}/SHA256SUMS: {}", dir, e.message()))?;
    let list = pk::sums(core::str::from_utf8(&sums_b).map_err(|_| String::from("amprenta datelor: SHA256SUMS nu e text"))?)?;
    let f = list.iter().find(|(_, n)| n == "ferestre.bin").map(|(h, _)| h.to_ascii_lowercase()).ok_or_else(|| String::from("amprenta datelor: ferestre.bin lipseste din SHA256SUMS"))?;
    let ib = crate::fs::read_all(&format!("{}/index.json", ix.dir)).map_err(|e| format!("amprenta datelor: nu pot citi {}/index.json: {}", ix.dir, e.message()))?;
    Ok((f, super::antrenare::sha256_hex(&ib)))
}

/// P6-435 c (the board): the windows of the package in [`PACHET_513_DIR`]: `SHA256SUMS` lists `reteta.json` and
/// `ferestre.bin`, both match it, the recipe has no patch phase, the list's header = the recipe's
/// (`KronosArgs::check_windows`), the data = W2; then [`windows_batches_513`].
pub fn package_windows_513(numar: usize, context: usize, per_step: usize, steps: usize) -> Result<(Loturi513, String), String> {
    use super::antrenare_pachet as pk;
    let d = PACHET_513_DIR;
    let read = |n: &str| -> Result<Vec<u8>, String> {
        let p = format!("{}/{}", d, n);
        crate::fs::read_all(&p).map_err(|e| format!("LIPSESTE PACHETUL: nu pot citi {} ({}; pachetul Kronos fara bucati `S181_R0_t152_s1163_start` copiat in {})", p, e.message(), d))
    };
    let sums_b = read("SHA256SUMS")?;
    let list = pk::sums(core::str::from_utf8(&sums_b).map_err(|_| String::from("SHA256SUMS nu e text"))?)?;
    let want = |n: &str| list.iter().find(|(_, x)| x == n).map(|(h, _)| h.clone()).ok_or_else(|| format!("{} lipseste din SHA256SUMS", n));
    let (want_r, want_f) = (want("reteta.json")?, want("ferestre.bin")?);
    let r = read("reteta.json")?;
    if super::antrenare::sha256_hex(&r) != want_r {
        return Err(String::from("reteta.json: SHA-256 nu e cel din SHA256SUMS"));
    }
    let json = core::str::from_utf8(&r).map_err(|_| String::from("reteta.json nu e text UTF-8"))?;
    let k = gpu_compute::run_loop::KronosArgs::from_command(super::antrenare_reteta::comanda_windows(json)?).map_err(|e| format!("reteta.json: {}", e))?;
    if k.k_bucata() != 1 {
        return Err(format!("reteta {} are faza pe bucati (K = {}); pe placa nu exista: doar pachetele fara bucati (S181_R0_t152_s1163_start)", k.reteta, k.k_bucata()));
    }
    let f = read("ferestre.bin")?;
    let fsha = super::antrenare::sha256_hex(&f);
    if fsha != want_f {
        return Err(format!("ferestre.bin: SHA-256 {}... nu e cel din SHA256SUMS ({}...)", &fsha[..16], want_f.get(..16).unwrap_or(&want_f)));
    }
    let w = gpu_compute::kfe1::Windows::parse(&f).map_err(|e| format!("ferestre.bin: {:?}", e))?;
    drop(f);
    k.check_windows(&w).map_err(|e| format!("ferestre.bin nu e al retetei: {:?}", e))?;
    let (ix, what) = package_data_513(d, true)?;
    let fp = data_fingerprint_513(d, &ix)?;
    let mut l = windows_batches_513(&w, ix, numar, context, per_step, steps, &what, 1)?;
    l.data_sha = Some(fp);
    let line = format!(
        "ferestrele din pachetul Kronos {} (--ferestre-pachet, P6-435 c): ferestre.bin SHA-256 {}... = SHA256SUMS, {} pasi x adunare {} x lot {} x context {}, K 1 = ale retetei {} (fara faza pe bucati); in locul tragerii generatorului",
        d, &fsha[..16], w.steps, w.accumulation, w.batch, w.context, k.reteta
    );
    Ok((l, line))
}

/// P6-435 c (SIMULARE): a window list made in memory as Kronos's (`kfe1::write`, starts drawn with seed 1163 over the
/// test disk's data, two groups), read through [`windows_batches_513`]: checked first that another shape, K = 4, too
/// few steps and a window past the end are refused, then that the batches handed out are the list's windows, bit for
/// bit, and not the generator's (seed 0).
pub fn sim_package_windows_513(numar: usize, context: usize, per_step: usize, steps: usize) -> Result<(Loturi513, String), String> {
    use gpu_compute::kfe1;
    let (ix, what) = windows_data_513(false)?;
    if ix.total <= context as u64 + 1 {
        return Err(format!("datele discului de test ({} simboluri) sunt mai scurte decat o fereastra", ix.total));
    }
    let n = steps * per_step * numar;
    let mut g = Mt19937::new(1163);
    let starts: Vec<i64> = (0..n).map(|_| g.randint(ix.total - context as u64 - 1) as i64).collect();
    let groups: Vec<u8> = (0..n).map(|i| (i % 2) as u8).collect();
    let names = ["en", "ro"];
    let make = |k: u32, st: &[i64]| -> Result<kfe1::Windows, String> {
        let f = kfe1::write(steps as u64, per_step as u32, numar as u32, context as u32, k, &names, st, &groups).map_err(|e| format!("{:?}", e))?;
        kfe1::Windows::parse(&f).map_err(|e| format!("{:?}", e))
    };
    let w = make(1, &starts)?;
    let mut past = starts.clone();
    past[n - 1] = (ix.total - context as u64) as i64;
    let refused = [
        windows_batches_513(&w, ix.clone(), numar + 1, context, per_step, steps, &what, 1).is_err(),
        windows_batches_513(&make(4, &starts)?, ix.clone(), numar, context, per_step, steps, &what, 1).is_err(),
        windows_batches_513(&w, ix.clone(), numar, context, per_step, steps + 1, &what, 1).is_err(),
        windows_batches_513(&make(1, &past)?, ix.clone(), numar, context, per_step, steps, &what, 1).is_err(),
    ];
    if !refused.iter().all(|x| *x) {
        return Err(format!("--ferestre-pachet (SIMULARE): o lista gresita a fost primita (alta forma / K 4 / prea putini pasi / fereastra dupa capat refuzate: {:?})", refused));
    }
    let l = windows_batches_513(&w, ix.clone(), numar, context, per_step, steps, &what, 1)?;
    let pos: Vec<u64> = starts.iter().map(|s| *s as u64).collect();
    let mut same = true;
    for k in [0, steps * per_step - 1, (steps * per_step) / 2, 0] {
        same &= l.batch(k)? == date_bucati::batch(&ix, &pos[k * numar..(k + 1) * numar], context as u64)?;
    }
    let other = board_batches_513(numar, context, 1)?.get(0)? != l.batch(0)?;
    if !same || !other {
        return Err(format!("--ferestre-pachet (SIMULARE): loturile nu sunt ferestrele listei (aceleasi: {}, altele decat ale semintei 0: {})", same, other));
    }
    let line = format!(
        "ferestrele din pachetul Kronos (--ferestre-pachet, P6-435 c; SIMULARE: ferestre.bin facut in memorie, samanta 1163, peste datele discului de test): {} pasi x adunare {} x lot {} x context {}, K 1; loturile = ferestrele listei, ACEIASI BITI (altele decat ale semintei 0); refuzate: alta forma, K 4, prea putini pasi, fereastra dupa capat",
        steps, per_step, numar, context
    );
    Ok((l, line))
}

/// P6-519 (SIMULARE): the window list of a recipe with a patch phase, made in memory as Kronos's (`kfe1::write`, the
/// starts drawn with seed 1163 over `ix`): both phases of a run read this one list. `context` in symbols.
fn sim_patch_list_513(ix: &date_bucati::Index, numar: usize, context: usize, per_step: usize, steps: usize, k: usize, list_k: u32) -> Result<gpu_compute::kfe1::Windows, String> {
    use gpu_compute::kfe1;
    let window = (context + k) as u64;
    if ix.total <= window {
        return Err(format!("datele discului de test ({} simboluri) sunt mai scurte decat o fereastra", ix.total));
    }
    let n = steps * per_step * numar;
    let mut g = Mt19937::new(1163);
    let starts: Vec<i64> = (0..n).map(|_| g.randint(ix.total - window) as i64).collect();
    let groups: Vec<u8> = (0..n).map(|i| (i % 2) as u8).collect();
    let f = kfe1::write(steps as u64, per_step as u32, numar as u32, context as u32, list_k, &["en", "ro"], &starts, &groups).map_err(|e| format!("{:?}", e))?;
    kfe1::Windows::parse(&f).map_err(|e| format!("{:?}", e))
}

/// P6-519 step 4 (SIMULARE): the token batches of the same list as [`sim_package_patches_513`], for the run that goes on
/// after the patch phase: the same starts, the index goes on, only the length of a window differs.
pub fn sim_package_after_patches_513(numar: usize, context: usize, per_step: usize, steps: usize, k: usize) -> Result<(Loturi513, String), String> {
    let (ix, what) = windows_data_513(false)?;
    let w = sim_patch_list_513(&ix, numar, context, per_step, steps, k, k as u32)?;
    let l = windows_batches_513(&w, ix, numar, context, per_step, steps, &what, k as u32)?;
    let line = format!(
        "faza pe simboluri dupa bucati (P6-519 pasul 4; SIMULARE: aceeasi ferestre.bin ca faza pe bucati, samanta 1163): {} pasi x {} loturi x {} ferestre de {} simboluri, K-ul listei {}",
        steps, per_step, numar, context + 1, k
    );
    Ok((l, line))
}

/// P6-519 step 2 (SIMULARE): the patch-phase batches of a window list made in memory as Kronos's (`kfe1::write`, K = `k`,
/// the starts drawn with seed 1163 over the test disk's data), read through `Bucati513`; checked first that a list
/// without patches (K = 1) and one with too few steps are refused.
pub fn sim_package_patches_513(numar: usize, context: usize, per_step: usize, steps: usize, k: usize) -> Result<(Loturi513, String), String> {
    use super::antrenare_ferestre::Bucati513;
    let (ix, what) = windows_data_513(false)?;
    let window = (context + k) as u64;
    let make = |list_k: u32| sim_patch_list_513(&ix, numar, context, per_step, steps, k, list_k);
    let w = make(k as u32)?;
    if Bucati513::new(&make(1)?, ix.clone(), numar, context, per_step, steps).is_ok() || Bucati513::new(&w, ix.clone(), numar, context, per_step, steps + 1).is_ok() {
        return Err(String::from("faza pe bucati (SIMULARE): o lista gresita a fost primita (K 1 / prea putini pasi)"));
    }
    let l = Loturi513::bucati(format!("{}; ferestrele fazei pe bucati (P6-519), K = {}", what, k), Bucati513::new(&w, ix.clone(), numar, context, per_step, steps)?);
    let s = w.start(steps * per_step * numar - 1).unwrap_or(0) as u64;
    if l.batch(steps * per_step - 1)?.0.get((numar - 1) * window as usize..) != Some(&date_bucati::slice(&ix, s, s + window)?[..]) {
        return Err(String::from("faza pe bucati (SIMULARE): ultima fereastra nu e cea din lista"));
    }
    let line = format!(
        "faza pe bucati (P6-519 pasul 2; SIMULARE: ferestre.bin facut in memorie, samanta 1163): {} pasi x {} loturi x {} ferestre de {} simboluri ({} pozitii x K {} + bucata tinta); refuzate: K 1, prea putini pasi",
        steps, per_step, numar, window, context / k, k
    );
    Ok((l, line))
}

/// P6-261: the SHA-256 of `initiale/<name>.f32` written in `reteta.json` → `fisiere` (the first `"sha256"` after the
/// file's key; the file's own SHA-256 is checked first, so its shape is known).
fn reteta_file_sha<'a>(reteta: &'a str, file: &str) -> Option<&'a str> {
    let key = format!("\"{}\": {{", file);
    let at = reteta.find(&key)? + key.len();
    let s = at + reteta[at..].find("\"sha256\": \"")? + "\"sha256\": \"".len();
    reteta.get(s..s + 64)
}

/// P6-261: #513's start weights from [`REAL_513_DIR`]: `reteta.json` (its SHA-256 = [`REAL_513_RETETA_SHA256`]), then
/// every tensor of `a` in `named_parameters()` order from `initiale/<name>.f32`, its size and its SHA-256 (from
/// `reteta.json`) checked. Returns the weights and a line saying what was read.
pub fn real_weights_513(a: &Arch) -> Result<(Vec<Vec<f32>>, String), String> {
    use super::antrenare::sha256_hex;
    let path = format!("{}/reteta.json", REAL_513_DIR);
    let rb = crate::fs::read_all(&path)
        .map_err(|_| format!("--date-reale: LIPSESC GREUTATILE #513: nu exista {} (Kronos le copiaza pe stick in E:\\antrenare\\pas_de_aur_513\\, S143)", path))?;
    let sum = sha256_hex(&rb);
    if sum != REAL_513_RETETA_SHA256 {
        return Err(format!("--date-reale: {} are SHA-256 {}, nu cel al pasului de aur #513 ({}...)", path, sum, &REAL_513_RETETA_SHA256[..16]));
    }
    let reteta = String::from_utf8_lossy(&rb).into_owned();
    let mut out = Vec::new();
    let mut bytes = 0u64;
    for t in a.tensors() {
        let file = format!("initiale/{}.f32", t.name);
        let want = reteta_file_sha(&reteta, &file).ok_or_else(|| format!("--date-reale: reteta.json nu are {}", file))?;
        let p = format!("{}/{}", REAL_513_DIR, file);
        let b = crate::fs::read_all(&p).map_err(|e| format!("--date-reale: nu pot citi {}: {}", p, e.message()))?;
        if b.len() != 4 * t.elements() {
            return Err(format!("--date-reale: {}: {} octeti, astept {}", p, b.len(), 4 * t.elements()));
        }
        if sha256_hex(&b) != want {
            return Err(format!("--date-reale: {}: SHA-256 nu e cel din reteta.json", p));
        }
        bytes += b.len() as u64;
        out.push(b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect());
    }
    let line = format!(
        "greutatile #513 de pornire din {}: {} tensori, {} MiB, reteta.json SHA-256 {}... si fiecare fisier verificate",
        REAL_513_DIR, out.len(), bytes >> 20, &REAL_513_RETETA_SHA256[..16]
    );
    Ok((out, line))
}
