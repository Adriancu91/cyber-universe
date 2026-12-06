//! P6-158 (C-161 point 5, C-158 point 10): `antrenare mini --placa-sim` — the whole training step of `antrenare mini`
//! done by the board's own list of launches (`nvidia_ga104::train_step::Plan::step`, the 13 training programs of the
//! small golden step that already ran on the RTX 3070 Ti in os-351) instead of Cyber-GPU's CPU oracle, on the
//! SIMULATED board (`gpu_sim::cmdproc`: the programs' CPU stand-ins behind the real control zone, QMDs and pushbuffer).
//! Every step is one submission, as on the board: the CPU writes the arena (weights, AdamW's m and v, the batch, the
//! segment lists), the list runs, the CPU reads back the per-row losses, the gradient norm, the weights and m, v.
//! The oracle runs beside it on the same batches from the same start (`--fara-oracol` drops it), so every step says
//! how far the board's list is from the oracle. Test builds only (`test-gpu-sim`): nothing here touches a real board.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use gpu_compute::train::{AdamW, Arch, Recipe};
use gpu_sim::cmdproc as c;
use nvidia_ga104::push::{self, PushBuf};
use nvidia_ga104::train_step::{self as ts, Plan, Prog};
use nvidia_ga104::transfer;

const VA: u64 = nvidia_ga104::mmu::VA_BASE;
/// The control zone of one step (cbuf + QMD per launch).
const ZONE: u64 = VA + 0x20_0000;
/// The timestamp records of one submission (16 bytes each).
const REC: u64 = VA + 0x30_0000;
const PUSH: u64 = VA + 0x32_0000;
/// First program; one 64 KiB slot each.
const PROGS: u64 = VA + 0x40_0000;
/// The arena (`Plan::new`).
const HEAP: u64 = VA + 0x100_0000;
/// Compute class C7C0 (`nvidia_rm570::regs::clc7c0`): `SET_OBJECT` is method 0, `AMPERE_COMPUTE_B` = 0xc7c0.
const SET_OBJECT: u32 = 0x0;
const AMPERE_COMPUTE_B: u32 = 0xc7c0;

fn prog_va(p: Prog) -> u64 {
    PROGS + 0x1_0000 * p.index() as u64
}

/// P6-166: `mm_tc` (the mixed step's matmul on the tensor cores) at slot 24, after every `Prog` slot and away from slot
/// 21, which cyber-gpu's note `C-160_P7g` asks for `ln_back_res`.
const TC: u64 = PROGS + 0x1_0000 * 24;
/// P6-176: `mm_tc_gelu` (cyber-gpu `338dbc3`, note `C-157_P2_gelu-pe-mm_tc`: proj-dX + GELU' on the tensor cores) at
/// slot 25, right after `mm_tc`; only with `--mixt --lipit`.
const TCG: u64 = PROGS + 0x1_0000 * 25;

/// Which arena / attention programs the step's list uses (P6-159, cyber-gpu `1b9f79d`, note C-160_P7_placi-in-pas).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// `Plan::new`: P kept per layer, the simple attention programs (13 programs, os-351 on the board).
    Simple,
    /// `Plan::new_p_only`: one shared P, rebuilt on the way back with `attn_p` (14 programs).
    POnly,
    /// `Plan::new_tiles`: P kept per layer, attention on the tiled `attn_*_2` programs (14 programs, os-364).
    Tiles,
    /// `Plan::new_p_only_tiles`: one shared P, the tiled attention, P rebuilt with `attn_p_tile` (15 programs).
    TilesPOnly,
}

impl Layout {
    /// The word after `--atentie` (`simpla`, `p`, `placi`, `placi-p`).
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "simpla" => Some(Self::Simple),
            "p" => Some(Self::POnly),
            "placi" => Some(Self::Tiles),
            "placi-p" => Some(Self::TilesPOnly),
            _ => None,
        }
    }

    /// For the report.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Simple => "atentia simpla, P pastrat pe strat (13 programe, Plan::new)",
            Self::POnly => "atentia simpla, un singur P refacut cu attn_p (14 programe, Plan::new_p_only)",
            Self::Tiles => "atentia pe placi attn_*_2, P pastrat pe strat (14 programe, Plan::new_tiles)",
            Self::TilesPOnly => "atentia pe placi attn_*_2, un singur P refacut cu attn_p_tile (15 programe, Plan::new_p_only_tiles)",
        }
    }

    fn plan(self, a: Arch, batch: usize, len: usize, inputs: &[u32]) -> gpu_core::error::GpuResult<Plan> {
        match self {
            Self::Simple => Plan::new(a, batch, len, inputs, HEAP),
            Self::POnly => Plan::new_p_only(a, batch, len, inputs, HEAP),
            Self::Tiles => Plan::new_tiles(a, batch, len, inputs, HEAP),
            Self::TilesPOnly => Plan::new_p_only_tiles(a, batch, len, inputs, HEAP),
        }
    }
}

/// The simulated board with every program of `train_step::PROGRAMS_ALL` in its memory.
pub struct SimBoard {
    cp: c::CommandProcessor,
    layout: Layout,
    /// P6-166 (`--mixt`): every matmul on `mm_tc` (f16 inputs, f32 sums, loss scale `ts::LOSS_SCALE`).
    mixed: bool,
    /// P6-170 (`--lipit`, cyber-gpu notes C-160_P7g / P7h): `ln_back_res` and `mm_train_gelu` glued into the step
    /// (`Plan::with_fused_back().with_fused_gelu()`, 3·L launches fewer, the same bits).
    fused: bool,
    /// P6-171 (`--recalcul`, cyber-gpu note C-160_P9): one set of layer buffers for all layers, every layer but the
    /// last re-runs its forward at the start of its backward (`Plan::with_recompute()`, 8·(L − 1) launches more,
    /// the same bits, a smaller arena).
    recompute: bool,
    first: u32,
    /// Launches sent so far.
    pub launches: usize,
}

/// What one step gave back.
pub struct StepOut {
    /// The distinct programs this step's list launched.
    pub programs: usize,
    pub loss: f32,
    pub norm: f32,
    pub launches: usize,
    /// P6-166: launches of this step on `mm_tc` (0 on the F32 list).
    pub tc: usize,
    /// Bytes of board memory the step's arena takes (`Plan::bytes`: weights, gradients, m, v, activations, logits).
    pub arena: u64,
}

impl SimBoard {
    pub fn new(layout: Layout, mixed: bool, fused: bool, recompute: bool) -> Result<Self, String> {
        ts::check_programs().map_err(|e| format!("SHA-256 al programelor: {:?}", e))?;
        let mut cp = c::CommandProcessor::new();
        let extra: &[Prog] = if fused { &ts::PROGRAMS_FUSED_BOTH_EXTRA } else { &[] };
        for &prog in ts::PROGRAMS_ALL.iter().chain(extra) {
            let code = prog.code();
            let _ = match prog {
                Prog::MmTrain => cp.register_program_with_needs(code, c::mm_train_on_cpu, c::MM_TRAIN_NEEDS),
                Prog::Xent => cp.register_program_with_needs(code, c::xent_on_cpu, c::XENT_NEEDS),
                Prog::LnFwd => cp.register_program_with_needs(code, c::ln_fwd_on_cpu, c::LN_FWD_NEEDS),
                Prog::LnBack => cp.register_program_with_needs(code, c::ln_back_on_cpu, c::LN_BACK_NEEDS),
                Prog::GeluTr => cp.register_program(code, c::gelu_tr_on_cpu),
                Prog::AttnFwd => cp.register_program(code, c::attn_fwd_on_cpu),
                Prog::AttnBack => cp.register_program(code, c::attn_back_on_cpu),
                Prog::EmbFwd => cp.register_program(code, c::emb_fwd_on_cpu),
                Prog::EmbBack => cp.register_program(code, c::emb_back_on_cpu),
                Prog::Gnorm => cp.register_program_with_needs(code, c::gnorm_on_cpu, c::GNORM_NEEDS),
                Prog::OptStep => cp.register_program(code, c::opt_step_on_cpu),
                Prog::Colsum => cp.register_program(code, c::colsum_on_cpu),
                Prog::Vadd => cp.register_program(code, c::vadd_on_cpu),
                Prog::AttnP => cp.register_program(code, c::attn_p_on_cpu),
                // The `_2` programs do the same operations in the same order as the first tiled ones: the same CPU
                // models (as `gpu_i10.rs`, P6-149).
                Prog::AttnFwdTile2 => cp.register_program(code, c::attn_fwd_tile_on_cpu),
                Prog::AttnBackTile0_2 => cp.register_program(code, c::attn_back_tile0_on_cpu),
                Prog::AttnBackTile2 => cp.register_program(code, c::attn_back_tile_on_cpu),
                Prog::AttnPTile => cp.register_program(code, c::attn_p_tile_on_cpu),
                // P6-170: the glued programs (slots 21 and 22; `mm_tc` stays at 24).
                Prog::LnBackRes => cp.register_program_with_needs(code, c::ln_back_res_on_cpu, c::LN_BACK_RES_NEEDS),
                Prog::MmTrainGelu => cp.register_program_with_needs(code, c::mm_train_gelu_on_cpu, c::MM_TRAIN_GELU_NEEDS),
                #[allow(unreachable_patterns)]
                _ => return Err(format!("programul {} nu are model pe procesor", prog.name())),
            };
            cp.mem.write(prog_va(prog), code);
        }
        if mixed {
            use nvidia_ga104::mm_tc as tc;
            let sha = super::antrenare::sha256_hex(tc::MM_TC);
            if sha != tc::MM_TC_SHA256 {
                return Err(format!("mm_tc: SHA-256 {} nu e cel din nota ({})", sha, tc::MM_TC_SHA256));
            }
            let _ = cp.register_program_with_needs(tc::MM_TC, c::mm_tc_on_cpu, c::MM_TC_NEEDS);
            cp.mem.write(TC, tc::MM_TC);
        }
        if mixed && fused {
            // P6-176 (note C-157_P2_gelu-pe-mm_tc): the mixed step with `with_fused_gelu` launches `mm_tc_gelu`.
            use nvidia_ga104::mm_tc_gelu as tg;
            let sha = super::antrenare::sha256_hex(tg::MM_TC_GELU);
            if sha != tg::MM_TC_GELU_SHA256 {
                return Err(format!("mm_tc_gelu: SHA-256 {} nu e cel din nota ({})", sha, tg::MM_TC_GELU_SHA256));
            }
            let _ = cp.register_program_with_needs(tg::MM_TC_GELU, c::mm_tc_gelu_on_cpu, c::MM_TC_GELU_NEEDS);
            cp.mem.write(TCG, tg::MM_TC_GELU);
        }
        Ok(Self { cp, layout, mixed, fused, recompute, first: 1, launches: 0 })
    }

    /// One AdamW step (`adamw_513`'s list with `adam`'s own lr / betas / eps / decay, clipping at 1.0) on the batch
    /// `inputs` → `targets`; `params`, `adam.m`, `adam.v` and `adam.t` come back as the board left them.
    pub fn step(
        &mut self,
        a: &Arch,
        (batch, len): (usize, usize),
        inputs: &[u32],
        targets: &[u32],
        params: &mut [Vec<f32>],
        adam: &mut AdamW,
    ) -> Result<StepOut, String> {
        fn e(what: &'static str) -> impl Fn(gpu_core::error::GpuError) -> String {
            move |err| format!("{}: {:?}", what, err)
        }
        let plan = self.layout.plan(*a, batch, len, inputs).map_err(e("planul"))?;
        let plan = if self.fused { plan.with_fused_back().with_fused_gelu() } else { plan };
        // The note C-160_P9: the arena moves with the recompute, so every address below comes from this plan.
        let plan = if self.recompute { plan.with_recompute().map_err(e("recalcularea"))? } else { plan };
        for (va, bytes) in plan.uploads(params, inputs, targets).map_err(e("urcarile"))? {
            self.cp.mem.write(va, &bytes);
        }
        // `uploads` starts m and v at zero (the golden step's first step); here they carry the run's AdamW state.
        let flat = |set: &[Vec<f32>]| set.iter().flatten().copied().collect::<Vec<f32>>();
        self.cp.mem.write_f32s(plan.m, &flat(&adam.m));
        self.cp.mem.write_f32s(plan.v, &flat(&adam.v));
        let t = adam.t + 1;
        let (zone, qmds, n, tc) = if self.mixed {
            // The note C-160_P7f: 1/S at `res + 16` after every `uploads`, then the mixed list and its zone.
            for (va, bytes) in plan.mixed_uploads(ts::LOSS_SCALE).map_err(e("urcarile pasului mixt"))? {
                self.cp.mem.write(va, &bytes);
            }
            let list = plan.step_mixed(Recipe::AdamW513, adam, t, ts::LOSS_SCALE).map_err(e("lista pasului mixt"))?;
            // P6-176: `TcGelu` runs on the tensor cores too.
            let tc = list.iter().filter(|l| matches!(l, ts::MixedLaunch::Tc { .. } | ts::MixedLaunch::TcGelu { .. })).count();
            let (zone, qmds) = if self.fused {
                ts::pack_mixed_gelu(&list, prog_va, TC, TCG, ZONE).map_err(e("zona de control (mixt, lipit)"))?
            } else {
                ts::pack_mixed(&list, prog_va, TC, ZONE).map_err(e("zona de control (mixt)"))?
            };
            (zone, qmds, list.len(), tc)
        } else {
            let list = plan.step(Recipe::AdamW513, adam, t).map_err(e("lista pasului"))?;
            let (zone, qmds) = ts::pack(&list, prog_va, ZONE).map_err(e("zona de control"))?;
            (zone, qmds, list.len(), 0)
        };
        if zone.len() as u64 > REC - ZONE {
            return Err(String::from("zona de control prea mare"));
        }
        self.cp.mem.write(ZONE, &zone);
        self.cp.mem.write(REC, &alloc::vec![0u8; 16 * (n + 1)]);
        let mut w = alloc::vec![0u32; 2 + transfer::sequence_words_fresh(n)];
        let mut pb = PushBuf::new(&mut w);
        pb.inc(1, SET_OBJECT, &[AMPERE_COMPUTE_B]).map_err(e("pushbuffer"))?;
        transfer::encode_sequence_fresh(&mut pb, &qmds, REC, self.first).map_err(e("pushbuffer"))?;
        let nw = pb.len();
        let bytes: Vec<u8> = w[..nw].iter().flat_map(|x| x.to_le_bytes()).collect();
        self.cp.mem.write(PUSH, &bytes);
        let entry = push::gpfifo_entry(PUSH, nw as u32, false).map_err(e("gpfifo"))?;
        self.cp.run_gpfifo(&[(entry.entry0, entry.entry1)]).map_err(e("placa simulata"))?;
        self.first = self.first.wrapping_add(n as u32 + 1);
        self.launches += n;
        let read = |va: u64, k: usize| self.cp.mem.read_f32s(va, k).map_err(e("citirea"));
        let loss = ts::Outcome::mean_loss(&read(plan.loss_rows, batch * len)?);
        let norm = read(plan.res, 1)?[0];
        if !norm.is_finite() {
            return Err(format!(
                "norma gradientului nu e un numar ({}): pasul se opreste{}",
                norm,
                if self.mixed { " (scara S prea mare)" } else { "" }
            ));
        }
        // The mixed list's `res[0]` is S × the norm (the gradients carry the loss scale).
        let norm = if self.mixed { norm / ts::LOSS_SCALE } else { norm };
        let new_w = plan.unflat(&read(plan.w, plan.n_params)?).map_err(e("greutatile"))?;
        let new_m = plan.unflat(&read(plan.m, plan.n_params)?).map_err(e("m"))?;
        let new_v = plan.unflat(&read(plan.v, plan.n_params)?).map_err(e("v"))?;
        for (dst, src) in params.iter_mut().zip(new_w) {
            *dst = src;
        }
        adam.m = new_m;
        adam.v = new_v;
        adam.t = t;
        Ok(StepOut { programs: plan.programs().len() + plan.fused_programs().len(), loss, norm, launches: n, tc, arena: plan.bytes() })
    }
}

/// P6-363 (C-170 U3 b, cyber-gpu `33ec45c`, note `C-170_G3_adunarea-loturilor`): what one accumulated run gave back.
pub struct AccumRun {
    /// Mean loss of every optimizer step (the mean of its micro-batches' mean losses).
    pub losses: Vec<f32>,
    /// The gradient norm of every optimizer step (read after its last micro-batch).
    pub norms: Vec<f32>,
    pub weights: Vec<Vec<f32>>,
    /// Launches of every optimizer step (all its micro-batches).
    pub launches: Vec<usize>,
    /// The arena with the accumulation area (`Plan::bytes` + `Accum::extra_bytes`).
    pub arena: u64,
    /// `Accum::extra_bytes` alone.
    pub extra: u64,
}

impl SimBoard {
    /// P6-363: `steps` AdamW steps (`adamw_513`'s recipe, clipping 1.0) of `n` micro-batches each, on the resident F32
    /// golden-step plan (`Plan::new` + `resident`, the simple layout only), with `nvidia_ga104::grad_accum::Accum`:
    /// micro-batch i of step s is `batches[pick(s, i)]`. At `n = 1` this is the plain resident step (`Plan::step`).
    /// The weights start at `params`, AdamW at zero (`opt` gives lr / betas / eps / decay).
    pub fn accum_run(
        &mut self,
        a: &Arch,
        (batch, len): (usize, usize),
        batches: &[(Vec<u32>, Vec<u32>)],
        params: &[Vec<f32>],
        opt: &AdamW,
        n: usize,
        steps: usize,
        pick: &dyn Fn(usize, usize) -> usize,
    ) -> Result<AccumRun, String> {
        use nvidia_ga104::grad_accum::Accum;
        fn e(what: &'static str) -> impl Fn(gpu_core::error::GpuError) -> String {
            move |err| format!("{}: {:?}", what, err)
        }
        if self.layout != Layout::Simple || self.mixed || self.fused || self.recompute {
            return Err(String::from("adunarea: doar pasul de aur F32 (atentia simpla, fara --mixt / --lipit / --recalcul)"));
        }
        let get = |s: usize, i: usize| batches.get(pick(s, i)).ok_or_else(|| String::from("adunarea: lotul lipseste"));
        let (x0, y0) = get(0, 0)?;
        let one = Plan::new(*a, batch, len, x0, HEAP).and_then(|p| p.resident()).map_err(e("planul rezident"))?;
        let acc = Accum::new(&one, n).map_err(e("adunarea"))?;
        let p0 = one.rebatch(x0).map_err(e("lotul 1"))?;
        for (va, bytes) in p0.uploads(params, x0, y0).map_err(e("urcarile"))?.into_iter().chain(acc.uploads(&one)) {
            self.cp.mem.write(va, &bytes);
        }
        let (mut losses, mut norms, mut launches) = (Vec::new(), Vec::new(), Vec::new());
        for s in 0..steps {
            let (mut sum, mut count, mut norm) = (0.0f64, 0usize, f32::NAN);
            for i in 0..n {
                let (x, y) = get(s, i)?;
                let plan = one.rebatch(x).map_err(e("lotul nou"))?;
                for (va, bytes) in plan.batch_uploads(x, y).map_err(e("urcarile lotului"))? {
                    self.cp.mem.write(va, &bytes);
                }
                let list = acc.micro(&plan, i, Recipe::AdamW513, opt, s as u32 + 1).map_err(e("lista micro-lotului"))?;
                count += list.len();
                self.submit(&list)?;
                let [(lr, ln), (nr, _)] = plan.step_reads();
                let rows = self.cp.mem.read_f32s(lr, (ln / 4) as usize).map_err(e("citirea pierderilor"))?;
                sum += ts::Outcome::mean_loss(&rows) as f64;
                if i + 1 == n {
                    norm = self.cp.mem.read_f32s(nr, 1).map_err(e("citirea normei"))?[0];
                }
            }
            if !norm.is_finite() {
                return Err(format!("adunarea: norma pasului {} nu e un numar ({})", s + 1, norm));
            }
            losses.push((sum / n as f64) as f32);
            norms.push(norm);
            launches.push(count);
        }
        let weights = one.unflat(&self.cp.mem.read_f32s(one.w, one.n_params).map_err(e("citirea greutatilor"))?).map_err(e("greutatile"))?;
        Ok(AccumRun { losses, norms, weights, launches, arena: one.bytes() + acc.extra_bytes(), extra: acc.extra_bytes() })
    }

    /// One submission of `list` on the simulated board (the same path as `step`).
    fn submit(&mut self, list: &[ts::Launch]) -> Result<(), String> {
        fn e(what: &'static str) -> impl Fn(gpu_core::error::GpuError) -> String {
            move |err| format!("{}: {:?}", what, err)
        }
        let (zone, qmds) = ts::pack(list, prog_va, ZONE).map_err(e("zona de control"))?;
        if zone.len() as u64 > REC - ZONE {
            return Err(String::from("zona de control prea mare"));
        }
        let n = list.len();
        self.cp.mem.write(ZONE, &zone);
        self.cp.mem.write(REC, &alloc::vec![0u8; 16 * (n + 1)]);
        let mut w = alloc::vec![0u32; 2 + transfer::sequence_words_fresh(n)];
        let mut pb = PushBuf::new(&mut w);
        pb.inc(1, SET_OBJECT, &[AMPERE_COMPUTE_B]).map_err(e("pushbuffer"))?;
        transfer::encode_sequence_fresh(&mut pb, &qmds, REC, self.first).map_err(e("pushbuffer"))?;
        let nw = pb.len();
        let bytes: Vec<u8> = w[..nw].iter().flat_map(|x| x.to_le_bytes()).collect();
        self.cp.mem.write(PUSH, &bytes);
        let entry = push::gpfifo_entry(PUSH, nw as u32, false).map_err(e("gpfifo"))?;
        self.cp.run_gpfifo(&[(entry.entry0, entry.entry1)]).map_err(e("placa simulata"))?;
        self.first = self.first.wrapping_add(n as u32 + 1);
        self.launches += n;
        Ok(())
    }
}

/// P6-376 (C-183 G2, cyber-gpu `8a867ed`, note `C-183_G2_faza-pe-bucati`): what a patch-phase run gave back.
pub struct PatchRun {
    pub losses: Vec<f32>,
    pub norms: Vec<f32>,
    pub weights: Vec<Vec<f32>>,
    /// Launches of one step.
    pub launches: usize,
    /// `Plan::bytes` of the patch plan.
    pub arena: u64,
}

impl SimBoard {
    /// P6-376: the three patch programs (`PROGRAMS_PATCH_EXTRA`: `emb_fwd_k`, `xent_k`, `emb_back_k`, slots 30–32,
    /// clear of `mm_tc` / `mm_tc_gelu` at 24 / 25) with their CPU stand-ins.
    pub fn with_patch_programs(mut self) -> Self {
        for &prog in ts::PROGRAMS_PATCH_EXTRA.iter() {
            let code = prog.code();
            let _ = match prog {
                Prog::EmbFwdK => self.cp.register_program(code, c::emb_fwd_k_on_cpu),
                Prog::XentK => self.cp.register_program_with_needs(code, c::xent_k_on_cpu, c::XENT_NEEDS),
                Prog::EmbBackK => self.cp.register_program(code, c::emb_back_k_on_cpu),
                #[allow(unreachable_patterns)]
                _ => continue,
            };
            self.cp.mem.write(prog_va(prog), code);
        }
        self
    }

    /// P6-376: `steps` patch-phase steps (`Plan::new_patches`, K tokens per patch, `adamw_513`'s list with `opt`'s
    /// lr / betas / eps / decay, clipping 1.0) on the same `windows` (`batch` windows of `(n + 1)·k` tokens), as
    /// Cyber-GPU's T424. The weights start at `params`, AdamW at zero.
    pub fn patch_run(
        &mut self,
        a: &Arch,
        (batch, n, k): (usize, usize, usize),
        windows: &[u32],
        params: &[Vec<f32>],
        opt: &AdamW,
        steps: usize,
    ) -> Result<PatchRun, String> {
        fn e(what: &'static str) -> impl Fn(gpu_core::error::GpuError) -> String {
            move |err| format!("{}: {:?}", what, err)
        }
        let plan = Plan::new_patches(*a, batch, n, k, windows, HEAP).map_err(e("planul pe bucati"))?;
        for (va, bytes) in plan.uploads_patches(params, windows).map_err(e("urcarile pe bucati"))? {
            self.cp.mem.write(va, &bytes);
        }
        let (mut losses, mut norms, mut launches) = (Vec::new(), Vec::new(), 0);
        for s in 1..=steps {
            let list = plan.step(Recipe::AdamW513, opt, s as u32).map_err(e("lista pasului pe bucati"))?;
            launches = list.len();
            self.submit(&list)?;
            let rows = self.cp.mem.read_f32s(plan.loss_rows, batch * n).map_err(e("citirea pierderilor"))?;
            losses.push(ts::Outcome::mean_loss(&rows));
            let norm = self.cp.mem.read_f32s(plan.res, 1).map_err(e("citirea normei"))?[0];
            if !norm.is_finite() {
                return Err(format!("pe bucati: norma pasului {} nu e un numar ({})", s, norm));
            }
            norms.push(norm);
        }
        let weights = plan.unflat(&self.cp.mem.read_f32s(plan.w, plan.n_params).map_err(e("citirea greutatilor"))?).map_err(e("greutatile"))?;
        Ok(PatchRun { losses, norms, weights, launches, arena: plan.bytes() })
    }
}

impl SimBoard {
    /// P6-379 (C-183 O1): **one** patch-phase step with the run's own AdamW state, as [`SimBoard::step`] is for the
    /// token phase: the weights, m and v go up from `params` / `adam` (so a run can pass from patches to tokens with the
    /// same AdamW, Cyber-GPU's 2d), the list is `Plan::new_patches`' with `adam`'s lr, and `params`, `adam.m`, `adam.v`,
    /// `adam.t` come back as the board left them.
    pub fn patch_step(
        &mut self,
        a: &Arch,
        (batch, n, k): (usize, usize, usize),
        windows: &[u32],
        params: &mut [Vec<f32>],
        adam: &mut AdamW,
    ) -> Result<StepOut, String> {
        fn e(what: &'static str) -> impl Fn(gpu_core::error::GpuError) -> String {
            move |err| format!("{}: {:?}", what, err)
        }
        let plan = Plan::new_patches(*a, batch, n, k, windows, HEAP).map_err(e("planul pe bucati"))?;
        for (va, bytes) in plan.uploads_patches(params, windows).map_err(e("urcarile pe bucati"))? {
            self.cp.mem.write(va, &bytes);
        }
        let flat = |set: &[Vec<f32>]| set.iter().flatten().copied().collect::<Vec<f32>>();
        self.cp.mem.write_f32s(plan.m, &flat(&adam.m));
        self.cp.mem.write_f32s(plan.v, &flat(&adam.v));
        let t = adam.t + 1;
        let list = plan.step(Recipe::AdamW513, adam, t).map_err(e("lista pasului pe bucati"))?;
        self.submit(&list)?;
        let read = |va: u64, k: usize| self.cp.mem.read_f32s(va, k).map_err(e("citirea"));
        let loss = ts::Outcome::mean_loss(&read(plan.loss_rows, batch * n)?);
        let norm = read(plan.res, 1)?[0];
        if !norm.is_finite() {
            return Err(format!("pe bucati: norma pasului nu e un numar ({})", norm));
        }
        let new_w = plan.unflat(&read(plan.w, plan.n_params)?).map_err(e("greutatile"))?;
        let new_m = plan.unflat(&read(plan.m, plan.n_params)?).map_err(e("m"))?;
        let new_v = plan.unflat(&read(plan.v, plan.n_params)?).map_err(e("v"))?;
        for (dst, src) in params.iter_mut().zip(new_w) {
            *dst = src;
        }
        adam.m = new_m;
        adam.v = new_v;
        adam.t = t;
        Ok(StepOut { programs: plan.programs().len(), loss, norm, launches: list.len(), tc: 0, arena: plan.bytes() })
    }
}
