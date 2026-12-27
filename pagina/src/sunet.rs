//! Sound made by scripts (Web Audio API, W3C): the nodes, their connections, the values that change in time, and the
//! samples that come out, a small block (128 frames) at a time. The rules of what scripts may ask are in `js/87-sunet.js`.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;
use core::f64::consts::PI;
use cyber_js::numbers::{atan2, ceil, cos, exp, floor, pow, sin, sqrt};

/// The channels of one block.
#[derive(Clone, Default)]
pub struct Bus {
    pub ch: Vec<Vec<f32>>,
    /// Nothing is heard (the channel is there, all zero).
    silent: bool,
}

/// How long the sound that comes from another context is held before it plays, in seconds.
const FEED_HELD: f64 = 0.08;

impl Bus {
    fn quiet(n: usize, q: usize) -> Bus {
        Bus { ch: vec![vec![0.0; q]; n.max(1)], silent: true }
    }
    /// So many channels, all zero, to be written.
    fn fresh(&mut self, n: usize, q: usize) {
        self.ch.resize(n.max(1), Vec::new());
        for c in &mut self.ch {
            c.clear();
            c.resize(q, 0.0);
        }
        self.silent = false;
    }
}

// ---- values that change in time

#[derive(Clone, Debug)]
pub enum Event {
    Set(f64, f64),
    Linear(f64, f64),
    Exponential(f64, f64),
    /// time, target, time constant
    Target(f64, f64, f64),
    /// time, duration, values
    Curve(f64, f64, Rc<Vec<f32>>),
    /// From here on the value stays as it is at that moment.
    Hold(f64),
}

impl Event {
    fn time(&self) -> f64 {
        match self {
            Event::Set(t, _) | Event::Linear(t, _) | Event::Exponential(t, _) | Event::Target(t, ..) | Event::Curve(t, ..) | Event::Hold(t) => *t,
        }
    }
}

/// What a value does after its last event.
#[derive(Clone, Debug)]
enum Course {
    Still(f64),
    /// from, since, target, constant
    Toward(f64, f64, f64, f64),
    Along(f64, f64, Rc<Vec<f32>>),
}

impl Course {
    fn at(&self, t: f64) -> f64 {
        match self {
            Course::Still(v) => *v,
            Course::Toward(v, since, to, k) => {
                if *k == 0.0 || t < *since {
                    if t < *since { *v } else { *to }
                } else {
                    to + (v - to) * exp(-(t - since) / k)
                }
            }
            Course::Along(since, long, l) => {
                let last = l.len().saturating_sub(1);
                if t >= since + long {
                    return l.last().copied().unwrap_or(0.0) as f64;
                }
                let x = (last as f64 / long * (t - since)).max(0.0);
                let k = (x as usize).min(last);
                let (a, b) = (l.get(k).copied().unwrap_or(0.0) as f64, l.get((k + 1).min(last)).copied().unwrap_or(0.0) as f64);
                a + (b - a) * (x - k as f64)
            }
        }
    }
}

pub struct Param {
    default: f64,
    least: f64,
    most: f64,
    /// Once for each block instead of once for each frame.
    slow: bool,
    events: Vec<Event>,
    course: Course,
    /// When the course of now began.
    since: f64,
    from: Vec<(u32, u32)>,
    /// What scripts read.
    pub now: f64,
    out: Vec<f32>,
    /// All of `out` is one number.
    even: bool,
    /// It has had an event.
    began: bool,
}

impl Param {
    /// The value at `t`, not looking at what is connected.
    fn at(&self, t: f64) -> f64 {
        let (mut c, mut since) = (self.course.clone(), self.since);
        for (i, e) in self.events.iter().enumerate() {
            match e {
                Event::Linear(end, v) | Event::Exponential(end, v) => {
                    if t < *end {
                        let v0 = c.at(since);
                        return ramp(matches!(e, Event::Linear(..)), since, v0, *end, *v, t);
                    }
                    c = Course::Still(*v);
                    since = *end;
                }
                _ if t < e.time() => return c.at(t),
                Event::Set(s, v) => (c, since) = (Course::Still(*v), *s),
                Event::Target(s, to, k) => (c, since) = (Course::Toward(c.at(*s), *s, *to, *k), *s),
                Event::Curve(s, d, l) => {
                    // (It may be held before its end.)
                    let cut = match self.events.get(i + 1) {
                        Some(Event::Hold(h)) if *h < s + d => Some(*h),
                        _ => None,
                    };
                    if t < cut.unwrap_or(s + d) {
                        return Course::Along(*s, *d, l.clone()).at(t);
                    }
                    if cut.is_some() {
                        (c, since) = (Course::Along(*s, *d, l.clone()), *s);
                        continue;
                    }
                    (c, since) = (Course::Still(l.last().copied().unwrap_or(0.0) as f64), s + d);
                }
                Event::Hold(s) => (c, since) = (Course::Still(c.at(*s)), *s),
            }
        }
        c.at(t)
    }
    /// Forgets the events that are over before `t`.
    fn past(&mut self, t: f64) {
        let mut n = 0;
        for (i, e) in self.events.iter().enumerate() {
            let cut = match (e, self.events.get(i + 1)) {
                (Event::Curve(s, d, _), Some(Event::Hold(h))) if *h < s + d => Some(*h),
                _ => None,
            };
            let over = match e {
                Event::Curve(s, d, _) => cut.unwrap_or(s + d),
                _ => e.time(),
            };
            if over > t {
                break;
            }
            match e {
                Event::Set(s, v) | Event::Linear(s, v) | Event::Exponential(s, v) => (self.course, self.since) = (Course::Still(*v), *s),
                Event::Target(s, to, k) => (self.course, self.since) = (Course::Toward(self.course.at(*s), *s, *to, *k), *s),
                Event::Curve(s, d, l) if cut.is_some() => (self.course, self.since) = (Course::Along(*s, *d, l.clone()), *s),
                Event::Curve(_, _, l) => (self.course, self.since) = (Course::Still(l.last().copied().unwrap_or(0.0) as f64), over),
                Event::Hold(s) => (self.course, self.since) = (Course::Still(self.course.at(*s)), *s),
            }
            n += 1;
        }
        self.began |= n > 0;
        self.events.drain(..n);
    }
    /// Adds an event after those of the same time; `now` = the time of the context.
    pub fn add(&mut self, mut e: Event, now: f64) {
        let t = e.time();
        let mut i = self.events.partition_point(|x| x.time() <= t);
        if matches!(e, Event::Linear(..) | Event::Exponential(..)) {
            // (A ramp begins where the event before it stands. One that goes toward a target is stopped now, or not begun.)
            let before = if i > 0 { Some(self.events[i - 1].clone()) } else { None };
            match before {
                Some(Event::Target(s, ..)) if s <= now => {
                    let v = self.at(now);
                    self.events.insert(i, Event::Set(now.max(s), v));
                    i += 1;
                }
                Some(Event::Target(s, ..)) => {
                    let v = {
                        let held = core::mem::take(&mut self.events);
                        self.events = held[..i - 1].to_vec();
                        let v = self.at(s);
                        self.events = held;
                        v
                    };
                    self.events[i - 1] = Event::Set(s, v);
                }
                None if !self.began || !matches!(self.course, Course::Still(_)) => {
                    let v = self.at(now);
                    self.course = Course::Still(v);
                    self.since = now;
                }
                _ => {}
            }
        }
        if let Event::Target(s, _, k) = &mut e
            && *k < 0.0
        {
            *s = now;
        }
        self.events.insert(i.min(self.events.len()), e);
    }
    pub fn cancel(&mut self, t: f64) {
        self.events.retain(|e| match e {
            Event::Curve(s, d, _) => s + d <= t,
            _ => e.time() < t,
        });
    }
    pub fn hold(&mut self, t: f64) {
        // What is under way at `t` goes on until then.
        let v = self.at(t);
        let next = self.events.iter().position(|e| e.time() > t);
        let mut under_way = None;
        if let Some(n) = next {
            match &self.events[n] {
                Event::Linear(..) => under_way = Some(Event::Linear(t, v)),
                Event::Exponential(..) => under_way = Some(Event::Exponential(t, v)),
                _ => {}
            }
        }
        self.events.retain(|e| e.time() <= t);
        match under_way {
            Some(e) => self.events.push(e),
            None => self.events.push(Event::Hold(t)),
        }
    }
    /// Does a time lie inside a curve, or would a curve of `d` seconds at `t` lie over something?
    pub fn clash(&self, t: f64, d: Option<f64>) -> bool {
        self.events.iter().any(|e| match (e, d) {
            (Event::Curve(s, l, _), None) => t > *s && t < s + l || t == *s,
            (Event::Curve(s, l, _), Some(d)) => t < s + l && *s < t + d,
            (e, Some(d)) => e.time() > t && e.time() < t + d,
            _ => false,
        })
    }
}

fn ramp(straight: bool, t0: f64, v0: f64, t1: f64, v1: f64, t: f64) -> f64 {
    if t <= t0 || t1 <= t0 {
        return v0;
    }
    let k = (t - t0) / (t1 - t0);
    if straight {
        v0 + (v1 - v0) * k
    } else if v0 * v1 <= 0.0 {
        v0
    } else {
        v0 * pow(v1 / v0, k)
    }
}

// ---- Fourier

pub struct Fourier {
    n: usize,
    turn: Vec<(f64, f64)>,
}

impl Fourier {
    /// `n` = a power of two.
    pub fn new(n: usize) -> Fourier {
        Fourier { n, turn: (0..n / 2).map(|i| -2.0 * PI * i as f64 / n as f64).map(|a| (cos(a), sin(a))).collect() }
    }
    pub fn run(&self, re: &mut [f64], im: &mut [f64], back: bool) {
        let n = self.n;
        if re.len() != n || im.len() != n || n < 2 {
            return;
        }
        let mut j = 0;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let (half, step) = (len / 2, n / len);
            for (r, m) in re.chunks_exact_mut(len).zip(im.chunks_exact_mut(len)) {
                let ((ra, rb), (ma, mb)) = (r.split_at_mut(half), m.split_at_mut(half));
                for k in 0..half {
                    let (c, s) = self.turn[k * step];
                    let s = if back { -s } else { s };
                    let (x, y) = (rb[k] * c - mb[k] * s, rb[k] * s + mb[k] * c);
                    (rb[k], mb[k]) = (ra[k] - x, ma[k] - y);
                    (ra[k], ma[k]) = (ra[k] + x, ma[k] + y);
                }
            }
            len *= 2;
        }
        if back {
            let k = 1.0 / n as f64;
            re.iter_mut().chain(im.iter_mut()).for_each(|v| *v *= k);
        }
    }
}

// ---- the nodes

/// A sound kept by a script: its channels, and how many frames a second.
#[derive(Clone, Default)]
pub struct Sound {
    pub ch: Vec<Vec<f32>>,
    pub rate: f64,
}

/// One turn of a wave, for each band of frequencies: with fewer overtones the higher it sounds.
pub struct Wave {
    tables: Vec<Vec<f32>>,
    pure: bool,
}
const TURN: usize = 4096;

impl Wave {
    /// `re`, `im` = the overtones. Tables: each has half the overtones of the one before it, three to an octave.
    pub fn new(re: &[f32], im: &[f32], normal: bool, pure: bool) -> Wave {
        let f = Fourier::new(TURN);
        let most = TURN / 2;
        let mut tables = Vec::new();
        let mut scale = 1.0;
        for t in 0..34 {
            let keep = floor(most as f64 * pow(2.0, -(t as f64) / 3.0)) as usize;
            let (mut a, mut b) = (vec![0.0f64; TURN], vec![0.0f64; TURN]);
            for k in 1..re.len().min(im.len()).min(most).min(keep + 1) {
                // a cos + b sin, as a sum of two turning numbers.
                let (x, y) = (re[k] as f64 * 0.5, im[k] as f64 * 0.5);
                (a[k], b[k], a[TURN - k], b[TURN - k]) = (x, -y, x, y);
            }
            f.run(&mut a, &mut b, true);
            let k = TURN as f64;
            a.iter_mut().for_each(|v| *v *= k);
            if t == 0 && normal {
                let top = a.iter().fold(0.0f64, |m, v| m.max(v.abs()));
                scale = if top > 0.0 { 1.0 / top } else { 1.0 };
            }
            a.iter_mut().for_each(|v| *v *= scale);
            a.push(a[0]);
            tables.push(a.into_iter().map(|v| v as f32).collect());
            if keep <= 1 {
                break;
            }
        }
        Wave { tables, pure }
    }
    fn at(&self, phase: f64, frequency: f64, rate: f64) -> f32 {
        if self.pure {
            return sin(2.0 * PI * phase) as f32;
        }
        let f = frequency.abs().max(1e-3);
        // So many overtones are under half the rate.
        let fit = rate * 0.5 / f;
        let level = (-3.0 * log2((fit / (TURN / 2) as f64).max(1e-9))).max(0.0);
        let k = (ceil(level) as usize).min(self.tables.len() - 1);
        let x = phase * TURN as f64;
        let i = (x as usize).min(TURN - 1);
        let t = &self.tables[k];
        t[i] + (t[i + 1] - t[i]) * (x - i as f64) as f32
    }
}

fn log2(x: f64) -> f64 {
    // The exponent, then the series of the rest.
    if !(x > 0.0) {
        return -1100.0;
    }
    let b = x.to_bits() as i64;
    let e = (b - 0x3FE6_A09E_667F_3BCD) >> 52;
    let m = f64::from_bits((b - (e << 52)) as u64);
    let s = (m - 1.0) / (m + 1.0);
    let q = s * s;
    let mut sum = 0.0;
    for k in (0..11).rev() {
        sum = sum * q + 1.0 / (2 * k + 1) as f64;
    }
    e as f64 + 2.0 * s * sum / core::f64::consts::LN_2
}
pub fn ln(x: f64) -> f64 {
    log2(x) * core::f64::consts::LN_2
}
fn decibels(x: f64) -> f64 {
    20.0 * ln(x) / core::f64::consts::LN_10
}

#[derive(Clone, Copy, Default)]
struct Memory {
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

/// A block after the transform.
type Turned = (Vec<f64>, Vec<f64>);

struct Echo {
    /// For each channel of the answer: its parts, transformed.
    parts: Vec<Vec<Turned>>,
    f: Fourier,
    /// For each channel that comes in: the last blocks, transformed, the newest first at `at`.
    past: Vec<Vec<Turned>>,
    last: Vec<Vec<f32>>,
    at: usize,
    channels: usize,
    /// Blocks of silence that still have an echo.
    tail: usize,
}

enum Kind {
    Destination,
    Gain,
    Constant,
    Oscillator { wave: Rc<Wave>, phase: f64 },
    Buffer { sound: Option<Rc<Sound>>, looped: bool, from: f64, to: f64, place: f64, begun: bool, offset: f64, length: Option<f64>, played: f64 },
    /// `wide`: how many channels each frame of the line had.
    Delay { line: Vec<Vec<f32>>, wide: Vec<u8>, at: usize, quiet: usize },
    Biquad { shape: u8, memory: Vec<Memory>, last: ([f64; 4], [f64; 5]), quiet: bool },
    Filter { b: Vec<f64>, a: Vec<f64>, memory: Vec<(Vec<f64>, Vec<f64>)>, quiet: usize },
    Splitter,
    Merger,
    Shaper { curve: Option<Rc<Vec<f32>>>, times: u8, rows: Vec<[Vec<f32>; 4]> },
    Pan,
    Panner { model: u8, distance: u8, numbers: [f64; 6] },
    Compressor { gain: f64, metering: f64, line: Vec<Vec<f32>>, at: usize, quiet: usize },
    Convolver { echo: Option<Box<Echo>> },
    Analyser { past: Vec<f32>, at: usize, size: usize, smooth: f64, spectrum: Vec<f32>, seen: u64 },
    /// `ScriptProcessorNode`: blocks of so many frames go to the script and come back.
    Script { size: usize, filled: usize, input: Vec<Vec<f32>>, output: Vec<Vec<f32>>, next: Vec<Vec<f32>>, outs: usize },
    /// `MediaElementAudioSourceNode`, and a `MediaStreamAudioSourceNode` of another context: samples given from outside
    /// (a film's sound, another context's output) at the rate `from`, played as they come; `pos` = where we are between
    /// the first two.
    /// `going`: enough has come to play without gaps (otherwise it waits, silent, until a little is held).
    Feed { data: Vec<VecDeque<f32>>, from: f64, pos: f64, going: bool },
    /// `AudioWorkletNode`: the script makes every block.
    Worklet { outs: Vec<usize>, ready: bool, given: Vec<Bus>, alive: bool },
}

struct Node {
    kind: Kind,
    from: Vec<Vec<(u32, u32)>>,
    count: usize,
    /// 0 = max, 1 = clamped-max, 2 = explicit
    mode: u8,
    discrete: bool,
    params: Vec<Param>,
    out: Vec<Bus>,
    /// For sources: from when, until when, is it over.
    start: f64,
    stop: f64,
    over: bool,
}

pub struct Audio {
    pub rate: f64,
    pub frame: u64,
    q: usize,
    nodes: BTreeMap<u32, Node>,
    next: u32,
    order: Vec<u32>,
    /// Delays that close a circle: they give first and take last.
    circle: Vec<u32>,
    mute: Vec<u32>,
    sorted: bool,
    /// The place in `order` where the block of now has stopped, waiting for a script.
    at: usize,

    /// What came out: the channels of the destination.
    pub result: Vec<Vec<f32>>,
    pub ended: Vec<u32>,
    /// The listener: its nine values are the parameters of node 0.
    pub work: u64,
    /// Nodes whose output is kept for a recorder (MediaRecorder): two channels each, until taken.
    pub taps: BTreeMap<u32, [Vec<f32>; 2]>,
    /// Nodes whose output goes to another context, by (node, the listener's number): its channels, until taken.
    pub sends: BTreeMap<(u32, u32), Vec<Vec<f32>>>,
}

/// Why `render` has stopped.
pub enum Stop {
    Done,
    /// This script node has a full block to hear.
    Script(u32),
    /// This worklet must make its block now.
    Worklet(u32),
}

pub fn param(default: f64, least: f64, most: f64, slow: bool) -> Param {
    Param { default, least, most, slow, events: Vec::new(), course: Course::Still(default), since: 0.0, from: Vec::new(), now: default, out: Vec::new(), even: true, began: false }
}
const BIG: f64 = 3.402_823_466_385_288_6e38;

impl Audio {
    /// Node 1 is the destination, node 0 the listener.
    pub fn new(rate: f64, channels: usize, q: usize) -> Audio {
        let mut a = Audio { rate, frame: 0, q: q.clamp(1, 1 << 20), nodes: BTreeMap::new(), next: 0, order: Vec::new(), circle: Vec::new(), mute: Vec::new(), sorted: false, at: 0, result: vec![Vec::new(); channels], ended: Vec::new(), work: 0, taps: BTreeMap::new(), sends: BTreeMap::new() };
        a.add(Kind::Gain, 0, 0);
        a.nodes.entry(0).and_modify(|n| n.params = [0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 1.0, 0.0].map(|d| param(d, -BIG, BIG, false)).into());
        a.add(Kind::Destination, 1, 0);
        a.nodes.entry(1).and_modify(|n| (n.count, n.mode) = (channels, 2));
        a
    }
    fn add(&mut self, kind: Kind, ins: usize, outs: usize) -> u32 {
        let id = self.next;
        self.next += 1;
        let q = self.q;
        self.nodes.insert(id, Node { kind, from: vec![Vec::new(); ins], count: 2, mode: 0, discrete: false, params: Vec::new(), out: (0..outs).map(|_| Bus::quiet(1, q)).collect(), start: f64::INFINITY, stop: f64::INFINITY, over: false });
        self.sorted = false;
        id
    }
    pub fn time(&self) -> f64 {
        self.frame as f64 / self.rate
    }
    /// A node of the kind that the script's side calls so; `n` = its numbers.
    pub fn node(&mut self, kind: &str, n: &[f64]) -> u32 {
        let g = |i: usize| n.get(i).copied().unwrap_or(0.0);
        let (nyquist, rate) = (self.rate / 2.0, self.rate);
        let cents = 1200.0 * log2(BIG);
        let any = |d: f64| param(d, -BIG, BIG, false);
        let (k, ins, outs, params) = match kind {
            "gain" => (Kind::Gain, 1, 1, vec![any(1.0)]),
            "constant" => (Kind::Constant, 0, 1, vec![any(1.0)]),
            "feed" => (Kind::Feed { data: Vec::new(), from: rate, pos: 0.0, going: false }, 0, 1, vec![]),
            "oscillator" => (Kind::Oscillator { wave: Rc::new(Wave { tables: vec![vec![0.0; TURN + 1]], pure: true }), phase: 0.0 }, 0, 1, vec![param(440.0, -nyquist, nyquist, false), param(0.0, -cents, cents, false)]),
            "buffer" => (
                Kind::Buffer { sound: None, looped: false, from: 0.0, to: 0.0, place: 0.0, begun: false, offset: 0.0, length: None, played: 0.0 },
                0,
                1,
                vec![param(1.0, -BIG, BIG, true), param(0.0, -BIG, BIG, true)],
            ),
            "delay" => (Kind::Delay { line: Vec::new(), wide: Vec::new(), at: 0, quiet: usize::MAX }, 1, 1, vec![param(0.0, 0.0, g(0), false)]),
            "biquad" => (Kind::Biquad { shape: 0, memory: Vec::new(), last: ([f64::NAN; 4], [0.0; 5]), quiet: true }, 1, 1, vec![param(350.0, 0.0, nyquist, false), param(0.0, -cents, cents, false), any(1.0), param(0.0, -BIG, 40.0 * ln(BIG) / core::f64::consts::LN_10, false)]),
            "iir" => {
                let nb = g(0) as usize;
                let (mut b, mut a) = (n.get(1..1 + nb).unwrap_or(&[]).to_vec(), n.get(1 + nb..).unwrap_or(&[]).to_vec());
                let a0 = a.first().copied().filter(|x| *x != 0.0).unwrap_or(1.0);
                b.iter_mut().chain(a.iter_mut()).for_each(|x| *x /= a0);
                (Kind::Filter { b, a, memory: Vec::new(), quiet: usize::MAX }, 1, 1, vec![])
            }
            "splitter" => (Kind::Splitter, 1, g(0) as usize, vec![]),
            "merger" => (Kind::Merger, g(0) as usize, 1, vec![]),
            "shaper" => (Kind::Shaper { curve: None, times: 1, rows: Vec::new() }, 1, 1, vec![]),
            "pan" => (Kind::Pan, 1, 1, vec![param(0.0, -1.0, 1.0, false)]),
            "panner" => (Kind::Panner { model: 0, distance: 1, numbers: [1.0, 10000.0, 1.0, 360.0, 360.0, 0.0] }, 1, 1, vec![any(0.0), any(0.0), any(0.0), any(1.0), any(0.0), any(0.0)]),
            "compressor" => (
                Kind::Compressor { gain: 1.0, metering: 0.0, line: Vec::new(), at: 0, quiet: usize::MAX },
                1,
                1,
                vec![param(-24.0, -100.0, 0.0, true), param(30.0, 0.0, 40.0, true), param(12.0, 1.0, 20.0, true), param(0.003, 0.0, 1.0, true), param(0.25, 0.0, 1.0, true)],
            ),
            "convolver" => (Kind::Convolver { echo: None }, 1, 1, vec![]),
            "analyser" => (Kind::Analyser { past: vec![0.0; 32768], at: 0, size: 2048, smooth: 0.8, spectrum: Vec::new(), seen: u64::MAX }, 1, 1, vec![]),
            "script" => {
                let (size, outs) = (g(0) as usize, g(2) as usize);
                (Kind::Script { size, filled: 0, input: vec![vec![0.0; size]; g(1) as usize], output: vec![vec![0.0; size]; outs], next: vec![vec![0.0; size]; outs], outs }, 1, 1, vec![])
            }
            // (inputs, channels of each output …; 0 = as many as come in)
            _ => (Kind::Worklet { outs: n.iter().skip(1).map(|x| *x as usize).collect(), ready: false, given: Vec::new(), alive: true }, g(0) as usize, n.len().saturating_sub(1), vec![]),
        };
        let _ = rate;
        let id = self.add(k, ins, outs);
        self.nodes.entry(id).and_modify(|n| n.params = params);
        id
    }
    pub fn worklet_param(&mut self, node: u32, default: f64, least: f64, most: f64, slow: bool) {
        if let Some(n) = self.nodes.get_mut(&node) {
            n.params.push(param(default, least, most, slow));
        }
    }
    pub fn drop(&mut self, id: u32) {
        if id > 1 && self.nodes.remove(&id).is_some() {
            for n in self.nodes.values_mut() {
                n.from.iter_mut().chain(n.params.iter_mut().map(|p| &mut p.from)).for_each(|l| l.retain(|x| x.0 != id));
            }
            self.sorted = false;
        }
    }
    pub fn param_mut(&mut self, node: u32, k: usize) -> Option<&mut Param> {
        self.nodes.get_mut(&node)?.params.get_mut(k)
    }
    /// `what`: 0 = the first value, 1 = once for each block.
    pub fn set_param(&mut self, node: u32, k: usize, what: u8, v: f64) {
        let t = self.time();
        if let Some(p) = self.param_mut(node, k) {
            match what {
                0 => {
                    if p.events.is_empty() {
                        (p.course, p.since) = (Course::Still(v), t);
                    } else {
                        p.add(Event::Set(t, v), t);
                    }
                    p.now = v;
                }
                _ => p.slow = v != 0.0,
            }
        }
    }
    /// The edge from output `out` of `a` to input `input` of `b`, or to its parameter.
    pub fn connect(&mut self, a: u32, out: u32, b: u32, input: usize, to_param: bool, on: bool) {
        if let Some(n) = self.nodes.get_mut(&b) {
            let l = if to_param { n.params.get_mut(input).map(|p| &mut p.from) } else { n.from.get_mut(input) };
            if let Some(l) = l {
                l.retain(|x| *x != (a, out));
                if on {
                    l.push((a, out));
                }
            }
        }
        self.sorted = false;
    }
    pub fn set(&mut self, id: u32, what: &str, v: f64) {
        let Some(n) = self.nodes.get_mut(&id) else { return };
        match (what, &mut n.kind) {
            ("count", _) => n.count = v as usize,
            ("mode", _) => n.mode = v as u8,
            ("discrete", _) => n.discrete = v != 0.0,
            ("start", _) => n.start = v,
            ("stop", _) => n.stop = v,
            ("shape", Kind::Biquad { shape, last, .. }) => (*shape, *last) = (v as u8, ([f64::NAN; 4], [0.0; 5])),
            ("loop", Kind::Buffer { looped, .. }) => *looped = v != 0.0,
            ("from", Kind::Buffer { from, .. }) => *from = v,
            ("to", Kind::Buffer { to, .. }) => *to = v,
            ("offset", Kind::Buffer { offset, .. }) => *offset = v,
            ("length", Kind::Buffer { length, .. }) => *length = Some(v),
            ("times", Kind::Shaper { times, .. }) => *times = v as u8,
            ("model", Kind::Panner { model, .. }) => *model = v as u8,
            ("distance", Kind::Panner { distance, .. }) => *distance = v as u8,
            (w, Kind::Panner { numbers, .. }) => {
                if let Some(i) = ["refDistance", "maxDistance", "rolloffFactor", "coneInnerAngle", "coneOuterAngle", "coneOuterGain"].iter().position(|x| *x == w) {
                    numbers[i] = v;
                }
            }
            ("size", Kind::Analyser { size, spectrum, .. }) => {
                *size = (v as usize).clamp(32, 32768);
                spectrum.clear();
            }
            ("smooth", Kind::Analyser { smooth, .. }) => *smooth = v,
            ("alive", Kind::Worklet { alive, .. }) => *alive = v != 0.0,
            _ => {}
        }
    }
    pub fn set_sound(&mut self, id: u32, s: Option<Rc<Sound>>, normal: bool) {
        let (q, rate) = (self.q, self.rate);
        let Some(n) = self.nodes.get_mut(&id) else { return };
        match &mut n.kind {
            Kind::Buffer { sound, .. } => *sound = s,
            Kind::Convolver { echo } => *echo = s.filter(|s| !s.ch.is_empty()).map(|s| Box::new(make_echo(&s, normal, q, rate))),
            _ => {}
        }
    }
    /// More samples for a feed node (one list per channel, at `rate`); `None` = what it has is forgotten.
    pub fn feed(&mut self, id: u32, rate: f64, ch: Option<&[Vec<f32>]>) {
        let most = (rate.clamp(1.0, 1e6) * 1.0) as usize;
        let Some(Kind::Feed { data, from, pos, going }) = self.nodes.get_mut(&id).map(|n| &mut n.kind) else { return };
        let Some(ch) = ch else {
            data.iter_mut().for_each(VecDeque::clear);
            *pos = 0.0;
            *going = false;
            return;
        };
        if ch.is_empty() || ch.len() > 32 || !(rate > 0.0 && rate.is_finite()) {
            return;
        }
        if *from != rate {
            // (Another rate: from now on, this.)
            *data = vec![VecDeque::new(); ch.len()];
            (*from, *pos, *going) = (rate, 0.0, false);
        } else if data.len() != ch.len() {
            // (Another number of channels: what is held stays, the new channels begin like the first one.)
            let first = data.first().cloned().unwrap_or_default();
            data.resize(ch.len(), first);
        }
        for (d, c) in data.iter_mut().zip(ch) {
            d.extend(c.iter().copied());
            // (Nobody takes them, the context is stopped: the oldest go.)
            if d.len() > most {
                let k = d.len() - most;
                d.drain(..k);
            }
        }
    }
    pub fn set_curve(&mut self, id: u32, c: Option<Vec<f32>>) {
        if let Some(Kind::Shaper { curve, .. }) = self.nodes.get_mut(&id).map(|n| &mut n.kind) {
            *curve = c.map(Rc::new);
        }
    }
    pub fn set_wave(&mut self, id: u32, w: Rc<Wave>) {
        if let Some(Kind::Oscillator { wave, .. }) = self.nodes.get_mut(&id).map(|n| &mut n.kind) {
            *wave = w;
        }
    }
    pub fn reduction(&self, id: u32) -> f64 {
        match self.nodes.get(&id).map(|n| &n.kind) {
            Some(Kind::Compressor { metering, .. }) => *metering,
            _ => 0.0,
        }
    }

    // ---- the order of the nodes

    fn sort(&mut self) {
        self.sorted = true;
        self.order.clear();
        self.circle.clear();
        self.mute.clear();
        // Groups of nodes that reach one another (Tarjan), without recursion.
        let ids: Vec<u32> = self.nodes.keys().copied().collect();
        let sources = |nodes: &BTreeMap<u32, Node>, id: u32| -> Vec<u32> {
            nodes.get(&id).map_or(Vec::new(), |n| n.from.iter().chain(n.params.iter().map(|p| &p.from)).flatten().map(|x| x.0).filter(|x| nodes.contains_key(x)).collect())
        };
        for round in 0..2 {
            let mut index: BTreeMap<u32, (u32, u32, bool)> = BTreeMap::new();
            let (mut count, mut stack, mut order) = (0, Vec::new(), Vec::new());
            let mut again = false;
            for start in &ids {
                if index.contains_key(start) {
                    continue;
                }
                let mut todo: Vec<(u32, Vec<u32>)> = Vec::new();
                let open = |id: u32, index: &mut BTreeMap<u32, (u32, u32, bool)>, stack: &mut Vec<u32>, count: &mut u32, circle: &[u32], nodes: &BTreeMap<u32, Node>| {
                    index.insert(id, (*count, *count, true));
                    *count += 1;
                    stack.push(id);
                    // (A delay of a circle has nothing before it.)
                    (id, if circle.contains(&id) { Vec::new() } else { sources(nodes, id) })
                };
                todo.push(open(*start, &mut index, &mut stack, &mut count, &self.circle, &self.nodes));
                while let Some((id, rest)) = todo.last_mut() {
                    let id = *id;
                    if let Some(n) = rest.pop() {
                        match index.get(&n).copied() {
                            None => {
                                let o = open(n, &mut index, &mut stack, &mut count, &self.circle, &self.nodes);
                                todo.push(o);
                            }
                            Some((k, _, true)) => {
                                index.entry(id).and_modify(|x| x.1 = x.1.min(k));
                            }
                            _ => {}
                        }
                        continue;
                    }
                    todo.pop();
                    let (own, low, _) = index.get(&id).copied().unwrap_or_default();
                    if let Some((up, _)) = todo.last() {
                        index.entry(*up).and_modify(|x| x.1 = x.1.min(low));
                    }
                    if own == low {
                        let mut group = Vec::new();
                        while let Some(x) = stack.pop() {
                            index.entry(x).and_modify(|i| i.2 = false);
                            group.push(x);
                            if x == id {
                                break;
                            }
                        }
                        let circle = group.len() > 1 || (!self.circle.contains(&id) && sources(&self.nodes, id).contains(&id));
                        if circle {
                            let delays: Vec<u32> = group.iter().copied().filter(|g| matches!(self.nodes.get(g).map(|n| &n.kind), Some(Kind::Delay { .. }))).collect();
                            if delays.is_empty() || round == 1 {
                                self.mute.extend(&group);
                            } else {
                                self.circle.extend(delays);
                                again = true;
                            }
                        }
                        order.extend(group);
                    }
                }
            }
            self.order = order;
            if !again {
                break;
            }
        }
    }

    // ---- one block

    /// The block of an input: everything connected to it, mixed for so many channels.
    fn gather(&mut self, from: &[(u32, u32)], count: usize, mode: u8, discrete: bool) -> Bus {
        let q = self.q;
        let mut n = 1;
        let mut loud = false;
        for (id, out) in from {
            if let Some(b) = self.nodes.get(id).and_then(|x| x.out.get(*out as usize)) {
                n = n.max(b.ch.len());
                loud |= !b.silent;
            }
        }
        let n = match mode {
            0 => n,
            1 => n.min(count),
            _ => count,
        }
        .max(1);
        let mut o = Bus::quiet(n, q);
        o.silent = !loud;
        if loud {
            for (id, out) in from {
                if let Some(b) = self.nodes.get(id).and_then(|x| x.out.get(*out as usize)).filter(|b| !b.silent) {
                    mix(&mut o.ch, &b.ch, discrete);
                }
            }
        }
        o
    }

    fn values(&mut self, id: u32) {
        let (q, rate, frame) = (self.q, self.rate, self.frame);
        let Some(count) = self.nodes.get(&id).map(|n| n.params.len()) else { return };
        for k in 0..count {
            let from = self.nodes.get(&id).map(|n| n.params[k].from.clone()).unwrap_or_default();
            let input = if from.is_empty() { None } else { Some(self.gather(&from, 1, 2, false)).filter(|b| !b.silent) };
            let Some(p) = self.nodes.get_mut(&id).and_then(|n| n.params.get_mut(k)) else { continue };
            let t0 = frame as f64 / rate;
            p.past(t0);
            let still = p.events.first().is_none_or(|e| !matches!(e, Event::Linear(..) | Event::Exponential(..)) && e.time() > t0 + q as f64 / rate) && matches!(p.course, Course::Still(_));
            p.out.clear();
            let fit = |p: &Param, v: f64| if v.is_nan() { p.default } else { v.clamp(p.least, p.most) } as f32;
            if p.slow || (still && input.is_none()) {
                let v = p.at(t0);
                p.now = v;
                let v = fit(p, v + input.map_or(0.0, |b| b.ch[0][0] as f64));
                p.out.resize(q, v);
                p.even = true;
                continue;
            }
            let mut v = p.now;
            p.even = false;
            for i in 0..q {
                if !still || i == 0 {
                    v = p.at((frame + i as u64) as f64 / rate);
                }
                let x = v + input.as_ref().map_or(0.0, |b| b.ch[0][i] as f64);
                let x = fit(p, x);
                p.out.push(x);
            }
            p.now = v;
        }
    }

    /// Renders so many frames (whole blocks), or until a script is needed.
    pub fn render(&mut self, frames: u64) -> Stop {
        let end = self.frame + frames;
        while self.frame < end {
            if !self.sorted && self.at == 0 {
                self.sort();
            }
            let first = self.at == 0;
            if first {
                self.values(0);
                for id in self.circle.clone() {
                    self.values(id);
                    self.delay_gives(id);
                }
            }
            while let Some(id) = self.order.get(self.at).copied() {
                if !self.circle.contains(&id) {
                    if self.mute.contains(&id) {
                        let q = self.q;
                        if let Some(n) = self.nodes.get_mut(&id) {
                            n.out.iter_mut().for_each(|b| *b = Bus::quiet(1, q));
                        }
                    } else if !self.play(id) {
                        return Stop::Worklet(id);
                    }
                    if !self.sends.is_empty() {
                        let (q, most) = (self.q, (self.rate * 1.0) as usize);
                        let b = self.nodes.get(&id).and_then(|n| n.out.first());
                        for ((_, l), keep) in self.sends.range_mut((id, 0)..=(id, u32::MAX)) {
                            let _ = l;
                            match b {
                                Some(b) if !b.silent => {
                                    // (Channels that come now begin with what the first one had: silence, as it was.)
                                    let had = keep.first().cloned().unwrap_or_default();
                                    keep.resize(b.ch.len(), had);
                                    for (k, c) in keep.iter_mut().zip(&b.ch) {
                                        k.extend_from_slice(c);
                                    }
                                }
                                _ => {
                                    if keep.is_empty() {
                                        keep.push(Vec::new());
                                    }
                                    keep.iter_mut().for_each(|k| k.resize(k.len() + q, 0.0));
                                }
                            }
                            for k in keep.iter_mut() {
                                if k.len() > most {
                                    k.drain(..k.len() - most);
                                }
                            }
                        }
                    }
                    if let Some(t) = self.taps.get_mut(&id) {
                        let q = self.q;
                        match self.nodes.get(&id).and_then(|n| n.out.first()) {
                            Some(b) if !b.silent => {
                                for (k, t) in t.iter_mut().enumerate() {
                                    let c = b.ch.get(k).or(b.ch.first());
                                    t.extend_from_slice(c.map_or(&[][..], |c| c.as_slice()));
                                }
                            }
                            _ => t.iter_mut().for_each(|t| t.resize(t.len() + q, 0.0)),
                        }
                        // (Nobody has taken them for ten seconds: the oldest go.)
                        let most = (self.rate * 10.0) as usize;
                        for t in t.iter_mut() {
                            if t.len() > most {
                                t.drain(..t.len() - most);
                            }
                        }
                    }
                }
                self.at += 1;
            }
            for id in self.circle.clone() {
                let Some((from, count, mode, discrete)) = self.nodes.get(&id).map(|n| (n.from[0].clone(), n.count, n.mode, n.discrete)) else { continue };
                let b = self.gather(&from, count, mode, discrete);
                self.delay_takes(id, &b);
            }
            self.at = 0;
            self.frame += self.q as u64;
            self.work += self.order.len() as u64 * 8;
            let full = self.nodes.iter().find(|(_, n)| matches!(&n.kind, Kind::Script { size, filled, .. } if filled >= size)).map(|(id, _)| *id);
            if let Some(id) = full {
                return Stop::Script(id);
            }
        }
        Stop::Done
    }

    /// What a script node has heard.
    pub fn heard(&mut self, id: u32) -> Vec<Vec<f32>> {
        match self.nodes.get_mut(&id).map(|n| &mut n.kind) {
            Some(Kind::Script { filled, input, output, next, .. }) => {
                *filled = 0;
                core::mem::swap(output, next);
                input.clone()
            }
            _ => Vec::new(),
        }
    }
    pub fn answered(&mut self, id: u32, ch: Vec<Vec<f32>>) {
        if let Some(Kind::Script { next, size, .. }) = self.nodes.get_mut(&id).map(|n| &mut n.kind) {
            *next = ch;
            next.iter_mut().for_each(|c| c.resize(*size, 0.0));
        }
    }
    /// The inputs of a worklet for the block of now (none = nothing is connected), and its parameters.
    pub fn worklet_inputs(&mut self, id: u32) -> (Vec<Vec<Vec<f32>>>, Vec<Vec<f32>>) {
        let Some(n) = self.nodes.get(&id) else { return Default::default() };
        let (from, count, mode, discrete) = (n.from.clone(), n.count, n.mode, n.discrete);
        let ins = from.iter().map(|l| {
            // (Nothing connected, or only what does not play: no channels at all.)
            let any = l.iter().any(|(x, o)| self.nodes.get(x).and_then(|n| n.out.get(*o as usize)).is_some_and(|b| !b.silent));
            if any { self.gather(l, count, mode, discrete).ch } else { Vec::new() }
        });
        let ins = ins.collect();
        let params = self.nodes.get(&id).map_or(Vec::new(), |n| n.params.iter().map(|p| if p.even { vec![p.out.first().copied().unwrap_or(0.0)] } else { p.out.clone() }).collect());
        (ins, params)
    }
    /// The channels that each output of a worklet has now.
    pub fn worklet_outputs(&self, id: u32, ins: &[Vec<Vec<f32>>]) -> Vec<usize> {
        match self.nodes.get(&id).map(|n| &n.kind) {
            Some(Kind::Worklet { outs, .. }) => outs.iter().map(|o| if *o == 0 { ins.first().map_or(1, |i| i.len().max(1)) } else { *o }).collect(),
            _ => Vec::new(),
        }
    }
    pub fn worklet_gives(&mut self, id: u32, outs: Vec<Vec<Vec<f32>>>) {
        let q = self.q;
        if let Some(Kind::Worklet { ready, given, .. }) = self.nodes.get_mut(&id).map(|n| &mut n.kind) {
            *ready = true;
            *given = outs.into_iter().map(|ch| if ch.is_empty() { Bus::quiet(1, q) } else { Bus { silent: false, ch: ch.into_iter().map(|mut c| { c.resize(q, 0.0); c }).collect() } }).collect();
        }
    }

    /// One node makes its block; `false` = a script has to make it.
    fn play(&mut self, id: u32) -> bool {
        let (q, rate, frame) = (self.q, self.rate, self.frame);
        let Some(n) = self.nodes.get(&id) else { return true };
        if id == 0 {
            return true;
        }
        if let Kind::Worklet { ready: false, alive: true, .. } = n.kind {
            self.values(id);
            return false;
        }
        let (count, mode, discrete) = (n.count, n.mode, n.discrete);
        let lists = n.from.clone();
        let merger = matches!(n.kind, Kind::Merger);
        if !n.params.is_empty() {
            self.values(id);
        }
        let mut ins: Vec<Bus> = Vec::with_capacity(lists.len());
        for l in &lists {
            ins.push(self.gather(l, count, mode, discrete));
        }
        self.work += 2 * q as u64 / 8;
        let ear: Option<[f64; 9]> = if matches!(self.nodes.get(&id).map(|n| &n.kind), Some(Kind::Panner { .. })) { self.nodes.get(&0).map(|l| core::array::from_fn(|i| l.params[i].out.first().copied().unwrap_or(0.0) as f64)) } else { None };
        let ear_moves = ear.is_some() && self.nodes.get(&0).is_some_and(|l| l.params.iter().any(|p| !p.even));
        let ears: Vec<Vec<f32>> = if ear_moves { self.nodes.get(&0).map_or(Vec::new(), |l| l.params.iter().map(|p| p.out.clone()).collect()) } else { Vec::new() };
        let Some(n) = self.nodes.get_mut(&id) else { return true };
        let Node { kind, params, out, start, stop, over, .. } = n;
        let t0 = frame as f64 / rate;
        // For sources: the frames that play.
        let span = |start: f64, stop: f64| {
            let k = |t: f64| ceil((t * rate - frame as f64) - 1e-9).clamp(0.0, q as f64) as usize;
            (k(start), k(stop))
        };
        match kind {
            Kind::Destination => {
                let b = &ins[0];
                for (o, c) in self.result.iter_mut().zip(b.ch.iter()) {
                    o.extend_from_slice(c);
                }
            }
            Kind::Gain => {
                let b = &ins[0];
                if b.silent {
                    out[0] = Bus::quiet(1, q);
                } else {
                    out[0].fresh(b.ch.len(), q);
                    let g = &params[0].out;
                    for (o, c) in out[0].ch.iter_mut().zip(&b.ch) {
                        for i in 0..q {
                            o[i] = c[i] * g[i];
                        }
                    }
                }
            }
            Kind::Feed { data, from, pos, going } => {
                // The other context makes its sound in steps of its own clock: what it gives is held a little (FEED_HELD
                // seconds) before it plays, so that the two clocks do not make gaps in it.
                let held = data.iter().map(VecDeque::len).min().unwrap_or(0) as f64;
                if !*going && held >= (*from * FEED_HELD).max(1.0) {
                    *going = true;
                }
                if !*going || data.iter().all(VecDeque::is_empty) {
                    *going = false;
                    out[0] = Bus::quiet(data.len().max(1), q);
                } else {
                    out[0].fresh(data.len(), q);
                    let step = if *from > 0.0 && from.is_finite() { *from / rate } else { 1.0 };
                    let len = data.iter().map(VecDeque::len).min().unwrap_or(0);
                    let mut p = *pos;
                    for k in 0..q {
                        let i = p as usize;
                        let f = (p - i as f64) as f32;
                        // (Nothing more yet: silence for the rest of the block.)
                        if i >= len || (f != 0.0 && i + 1 >= len) {
                            *going = false;
                            break;
                        }
                        for (o, d) in out[0].ch.iter_mut().zip(data.iter()) {
                            o[k] = if f == 0.0 { d[i] } else { d[i] + (d[i + 1] - d[i]) * f };
                        }
                        p += step;
                    }
                    let used = (p as usize).min(len);
                    for d in data.iter_mut() {
                        d.drain(..used);
                    }
                    *pos = p - used as f64;
                }
            }
            Kind::Constant => {
                let (a, b) = span(*start, *stop);
                if *over || *start == f64::INFINITY || a >= q || a >= b {
                    out[0] = Bus::quiet(1, q);
                } else {
                    out[0].fresh(1, q);
                    out[0].ch[0][a..b].copy_from_slice(&params[0].out[a..b]);
                }
                if !*over && *start != f64::INFINITY && *stop <= t0 + q as f64 / rate {
                    *over = true;
                    self.ended.push(id);
                }
            }
            Kind::Oscillator { wave, phase } => {
                let (a, b) = span(*start, *stop);
                if *over || *start == f64::INFINITY || a >= q || a >= b {
                    out[0] = Bus::quiet(1, q);
                } else {
                    out[0].fresh(1, q);
                    let nyquist = rate / 2.0;
                    let at = |i: usize| {
                        let d = params[1].out[i] as f64;
                        (params[0].out[i] as f64 * if d == 0.0 { 1.0 } else { pow(2.0, d / 1200.0) }).clamp(-nyquist, nyquist)
                    };
                    let even = params[0].even && params[1].even;
                    let mut f = at(a);
                    if *start >= t0 - 1e-12 {
                        // It begins between two frames: the first one is already a little further.
                        *phase = ((frame + a as u64) as f64 - *start * rate).clamp(0.0, 1.0) * f / rate;
                        *phase -= floor(*phase);
                    }
                    for i in a..b {
                        if !even {
                            f = at(i);
                        }
                        out[0].ch[0][i] = if f.abs() >= nyquist { 0.0 } else { wave.at(*phase, f, rate) };
                        *phase += f / rate;
                        *phase -= floor(*phase);
                    }
                }
                if !*over && *start != f64::INFINITY && *stop <= t0 + q as f64 / rate {
                    *over = true;
                    self.ended.push(id);
                }
            }
            Kind::Buffer { sound, looped, from, to, place, begun, offset, length, played } => {
                let none = sound.as_ref().is_none_or(|s| s.ch.first().is_none_or(|c| c.is_empty()));
                if *over || *start == f64::INFINITY || (*start >= t0 + q as f64 / rate && !none) {
                    out[0] = Bus::quiet(1, q);
                    if !*over && *start != f64::INFINITY && *stop <= t0 + q as f64 / rate {
                        *over = true;
                        self.ended.push(id);
                    }
                    return true;
                }
                let Some(s) = sound.as_ref().filter(|s| s.ch.first().is_some_and(|c| !c.is_empty())) else {
                    out[0] = Bus::quiet(1, q);
                    // (With no sound it is over at once.)
                    *over = true;
                    self.ended.push(id);
                    return true;
                };
                let (frames, long) = (s.ch[0].len() as f64, s.ch[0].len() as f64 / s.rate);
                let speed = {
                    let d = params[1].out[0] as f64;
                    let v = params[0].out[0] as f64 * if d == 0.0 { 1.0 } else { pow(2.0, d / 1200.0) };
                    if v.is_finite() { v } else { 1.0 }
                };
                let step = speed * s.rate / rate;
                let (mut l0, mut l1) = (0.0, frames);
                if *looped && *from >= 0.0 && *to > 0.0 && *from < *to {
                    (l0, l1) = ((*from).min(long) * s.rate, (*to).min(long) * s.rate);
                }
                let loops = *looped && l1 > l0;
                out[0].fresh(s.ch.len(), q);
                let mut finished = false;
                let mut any = false;
                for i in 0..q {
                    let t = (frame + i as u64) as f64 / rate;
                    if t + 1e-9 / rate < *start {
                        continue;
                    }
                    if t >= *stop - 1e-9 / rate {
                        finished = true;
                        break;
                    }
                    if !*begun {
                        *begun = true;
                        // (A start between two frames: the first frame is already a little further in the sound.)
                        let late = (t - *start).max(0.0);
                        let late = if late * rate < 1e-6 { 0.0 } else { late };
                        *place = offset.clamp(0.0, long) * s.rate + late * speed * s.rate;
                        *played = late * speed.abs();
                        if (*place - floor(*place + 0.5)).abs() < 1e-7 * frames.max(1.0) {
                            *place = floor(*place + 0.5);
                        }
                    }
                    if length.is_some_and(|l| *played >= l - 1e-9) {
                        finished = true;
                        break;
                    }
                    if loops {
                        // Only once it has been inside the loop does it stay there.
                        if step >= 0.0 && *place >= l1 || step < 0.0 && *place < l0 {
                            let w = l1 - l0;
                            *place = l0 + (*place - l0) - floor((*place - l0) / w) * w;
                        }
                    } else if *place >= frames || *place < 0.0 {
                        finished = true;
                        break;
                    }
                    let k = floor(*place);
                    let mut x = *place - k;
                    if x < 1e-9 {
                        x = 0.0;
                    }
                    let k0 = k.max(0.0) as usize;
                    for (o, c) in out[0].ch.iter_mut().zip(&s.ch) {
                        let a = c.get(k0).copied().unwrap_or(0.0);
                        o[i] = if x == 0.0 {
                            a
                        } else {
                            let next = if loops && k + 1.0 >= l1 { l0 as usize } else { k0 + 1 };
                            match c.get(next) {
                                Some(b) => a + (*b - a) * x as f32,
                                // After the last frame: as the last two go.
                                None => {
                                    let before = if k0 > 0 { c[k0 - 1] } else { a };
                                    if k0 > 0 { a + (a - before) * x as f32 } else { a }
                                }
                            }
                        };
                    }
                    any = true;
                    *place += step;
                    *played += speed.abs() / rate;
                }
                if !any && finished {
                    out[0] = Bus::quiet(1, q);
                }
                if finished || (!loops && step > 0.0 && *place >= frames) || *stop <= t0 + q as f64 / rate || (length.is_some_and(|l| *played >= l - 1e-9)) {
                    *over = true;
                    self.ended.push(id);
                }
            }
            Kind::Delay { .. } => {
                let b = core::mem::take(&mut ins[0]);
                self.delay_takes(id, &b);
                self.delay_gives(id);
            }
            Kind::Biquad { shape, memory, last, quiet } => {
                let b = &ins[0];
                let ring = memory.iter().any(|m| m.y1.abs() + m.y2.abs() + m.x1.abs() + m.x2.abs() > 1e-12);
                if b.silent && !ring {
                    *quiet = true;
                    memory.clear();
                    out[0] = Bus::quiet(1, q);
                } else {
                    *quiet = false;
                    let chans = if b.silent { memory.len() } else { b.ch.len() };
                    memory.resize(chans, Memory::default());
                    out[0].fresh(chans, q);
                    let even = params.iter().all(|p| p.even);
                    let mut c = last.1;
                    for i in 0..q {
                        if i == 0 || !even {
                            let v = core::array::from_fn(|k| params[k].out[i] as f64);
                            if last.0 != v {
                                *last = (v, biquad(*shape, v, rate));
                            }
                            c = last.1;
                        }
                        for (k, m) in memory.iter_mut().enumerate() {
                            let x = if b.silent { 0.0 } else { b.ch[k][i] as f64 };
                            let y = c[0] * x + c[1] * m.x1 + c[2] * m.x2 - c[3] * m.y1 - c[4] * m.y2;
                            let y = if y.abs() < 1e-30 { 0.0 } else { y };
                            *m = Memory { x1: x, x2: m.x1, y1: y, y2: m.y1 };
                            out[0].ch[k][i] = y as f32;
                        }
                    }
                }
            }
            Kind::Filter { b, a, memory, quiet } => {
                let x = &ins[0];
                if x.silent { *quiet = quiet.saturating_add(1) } else { *quiet = 0 }
                let ring = memory.iter().any(|m| m.0.iter().chain(&m.1).any(|v| v.abs() > 1e-12));
                if x.silent && !ring {
                    out[0] = Bus::quiet(1, q);
                } else {
                    let chans = if x.silent { memory.len() } else { x.ch.len() };
                    memory.resize(chans, (vec![0.0; b.len()], vec![0.0; a.len()]));
                    out[0].fresh(chans, q);
                    for (k, (xs, ys)) in memory.iter_mut().enumerate() {
                        for i in 0..q {
                            xs.rotate_right(1);
                            xs[0] = if x.silent { 0.0 } else { x.ch[k][i] as f64 };
                            let mut y: f64 = b.iter().zip(xs.iter()).map(|(b, x)| b * x).sum();
                            y -= a.iter().skip(1).zip(ys.iter()).map(|(a, y)| a * y).sum::<f64>();
                            let y = if y.abs() < 1e-30 { 0.0 } else { y };
                            ys.rotate_right(1);
                            ys[0] = y;
                            out[0].ch[k][i] = y as f32;
                        }
                    }
                }
            }
            Kind::Splitter => {
                let b = &ins[0];
                for (k, o) in out.iter_mut().enumerate() {
                    match b.ch.get(k).filter(|_| !b.silent) {
                        Some(c) => *o = Bus { ch: vec![c.clone()], silent: false },
                        None => *o = Bus::quiet(1, q),
                    }
                }
            }
            Kind::Merger => {
                let loud = merger && ins.iter().any(|b| !b.silent);
                let ch = ins.iter_mut().map(|b| b.ch.swap_remove(0)).collect();
                out[0] = Bus { ch, silent: !loud };
            }
            Kind::Shaper { curve, times, rows } => {
                let b = &ins[0];
                match curve {
                    None => out[0] = b.clone(),
                    Some(c) => {
                        // (A curve may make something of silence.)
                        out[0].fresh(b.ch.len(), q);
                        rows.resize(b.ch.len(), Default::default());
                        for ((o, x), r) in out[0].ch.iter_mut().zip(&b.ch).zip(rows.iter_mut()) {
                            match times {
                                2 | 4 => oversample(c, x, o, *times, r),
                                _ => {
                                    for i in 0..q {
                                        o[i] = bend(c, x[i]);
                                    }
                                }
                            }
                        }
                        if b.silent && out[0].ch.iter().flatten().all(|v| *v == 0.0) {
                            out[0] = Bus::quiet(1, q);
                        }
                    }
                }
            }
            Kind::Pan => {
                let b = &ins[0];
                if b.silent {
                    out[0] = Bus::quiet(1, q);
                    return true;
                }
                out[0].fresh(2, q);
                let p = &params[0];
                let (l, r) = out[0].ch.split_at_mut(1);
                let (mut g, mut side) = ((0.0f64, 0.0f64), 0.0f32);
                for i in 0..q {
                    if i == 0 || !p.even {
                        side = p.out[i];
                        let x = side as f64;
                        let x = if b.ch.len() == 1 { (x + 1.0) / 2.0 } else if x <= 0.0 { x + 1.0 } else { x };
                        g = (cos(x * PI / 2.0), sin(x * PI / 2.0));
                    }
                    (l[0][i], r[0][i]) = spread(&b.ch, i, g, side <= 0.0);
                }
            }
            Kind::Panner { model: _, distance, numbers } => {
                let b = &ins[0];
                if b.silent {
                    out[0] = Bus::quiet(1, q);
                    return true;
                }
                out[0].fresh(2, q);
                let Some(ear) = ear else { return true };
                let even = params.iter().all(|p| p.even) && !ear_moves;
                let (l, r) = out[0].ch.split_at_mut(1);
                let (mut g, mut left, mut far) = ((0.0, 0.0), false, 0.0);
                for i in 0..q {
                    if i == 0 || !even {
                        let at: [f64; 3] = core::array::from_fn(|k| params[k].out[i] as f64);
                        let to: [f64; 3] = core::array::from_fn(|k| params[3 + k].out[i] as f64);
                        let e = if ear_moves { core::array::from_fn(|k| ears[k][i] as f64) } else { ear };
                        let az = azimuth(at, &e);
                        (g, left) = (angle_gains(az, b.ch.len() == 1), az <= 0.0);
                        far = farness(*distance, numbers, at, &e) * cone(numbers, at, to, &e);
                    }
                    let (x, y) = spread(&b.ch, i, g, left);
                    (l[0][i], r[0][i]) = (x * far as f32, y * far as f32);
                }
            }
            Kind::Compressor { gain, metering, line, at, quiet } => {
                let b = &ins[0];
                if b.silent { *quiet = quiet.saturating_add(q) } else { *quiet = 0 }
                let late = (0.006 * rate) as usize;
                if *quiet > late + q && *quiet != 0 {
                    out[0] = Bus::quiet(1, q);
                    *metering = 0.0;
                    *gain = 1.0;
                    return true;
                }
                let chans = b.ch.len().max(line.len()).max(1);
                line.resize(chans, vec![0.0; late.max(1)]);
                out[0].fresh(chans, q);
                let v: [f64; 5] = core::array::from_fn(|k| params[k].out[0] as f64);
                compress(v, b, line, at, &mut out[0], gain, metering, rate);
            }
            Kind::Convolver { echo } => {
                let b = &ins[0];
                match echo {
                    None => out[0] = Bus::quiet(1, q),
                    Some(e) => {
                        if b.silent && e.tail == 0 {
                            out[0] = Bus::quiet(1, q);
                        } else {
                            e.tail = if b.silent { e.tail - 1 } else { e.parts.first().map_or(1, |p| p.len() + 1) };
                            resound(e, b, &mut out[0], q);
                            self.work += e.parts.len() as u64 * e.parts.first().map_or(0, |p| p.len() as u64) * q as u64 / 8;
                        }
                    }
                }
            }
            Kind::Analyser { past, at, .. } => {
                let b = &ins[0];
                let mut m = vec![vec![0.0; q]];
                if !b.silent {
                    mix(&mut m, &b.ch, false);
                }
                for v in &m[0] {
                    past[*at] = *v;
                    *at = (*at + 1) % past.len();
                }
                out[0] = b.clone();
            }
            Kind::Script { size, filled, input, output, outs, .. } => {
                let b = &ins[0];
                let mut m = vec![vec![0.0; q]; input.len().max(1)];
                if !b.silent {
                    mix(&mut m, &b.ch, discrete);
                }
                for (i, c) in input.iter_mut().zip(&m) {
                    for k in 0..q.min(size.saturating_sub(*filled)) {
                        i[*filled + k] = c[k];
                    }
                }
                if *outs == 0 {
                    out[0] = Bus::quiet(1, q);
                } else {
                    out[0].fresh(*outs, q);
                    for (o, c) in out[0].ch.iter_mut().zip(output.iter()) {
                        for k in 0..q {
                            o[k] = c.get(*filled + k).copied().unwrap_or(0.0);
                        }
                    }
                }
                *filled += q;
            }
            Kind::Worklet { ready, given, alive, .. } => {
                if *alive || *ready {
                    for (o, g) in out.iter_mut().zip(given.drain(..)) {
                        *o = g;
                    }
                } else {
                    out.iter_mut().for_each(|b| *b = Bus::quiet(1, q));
                }
                *ready = false;
            }
        }
        true
    }

    fn delay_takes(&mut self, id: u32, b: &Bus) {
        let (q, rate) = (self.q, self.rate);
        let Some(n) = self.nodes.get_mut(&id) else { return };
        let most = n.params[0].most;
        let Kind::Delay { line, wide, at, quiet } = &mut n.kind else { return };
        let long = ceil(most * rate) as usize + 2 * q + 2;
        if b.silent { *quiet = quiet.saturating_add(q) } else { *quiet = 0 }
        let chans = line.len().max(if b.silent { 1 } else { b.ch.len() });
        if chans > line.len() {
            // One channel that becomes two sounds the same on both sides.
            let old = core::mem::take(line);
            *line = vec![vec![0.0; long]; chans];
            if !old.is_empty() {
                mix(line, &old, false);
            }
        }
        wide.resize(long, 0);
        for i in 0..q {
            wide[(*at + i) % long] = if b.silent { 0 } else { b.ch.len() as u8 };
        }
        let mut m = vec![vec![0.0; q]; line.len()];
        if !b.silent {
            mix(&mut m, &b.ch, false);
        }
        for (l, c) in line.iter_mut().zip(&m) {
            for (i, v) in c.iter().enumerate() {
                let k = (*at + i) % long;
                l[k] = *v;
            }
        }
        *at = (*at + q) % long;
    }
    fn delay_gives(&mut self, id: u32) {
        let (q, rate) = (self.q, self.rate);
        let circle = self.circle.contains(&id);
        let Some(n) = self.nodes.get_mut(&id) else { return };
        let p = &n.params[0];
        let most = p.most;
        let Kind::Delay { line, wide, at, quiet } = &mut n.kind else { return };
        let long = ceil(most * rate) as usize + 2 * q + 2;
        if line.is_empty() || *quiet > long + q {
            n.out[0] = Bus::quiet(1, q);
            return;
        }
        n.out[0].fresh(line.len(), q);
        let mut most = 0;
        for (o, l) in n.out[0].ch.iter_mut().zip(line.iter()) {
            for (i, o) in o.iter_mut().enumerate() {
                let mut d = p.out[i] as f64 * rate;
                // (What has just been written ends at `at`; in a circle the block of now is not there yet.)
                let mut back = (q - i) as f64;
                if circle {
                    d = d.max(q as f64);
                    back = -(i as f64);
                }
                let x = *at as f64 + long as f64 - back - d;
                let k = floor(x);
                let f = (x - k) as f32;
                let (k0, k1) = (k as usize % long, (k as usize + 1) % long);
                most = most.max(wide[k0]).max(if f < 1e-6 { 0 } else { wide[k1] });
                let (a, b) = (l[k0], l[k1]);
                *o = if f < 1e-6 { a } else { a + (b - a) * f };
            }
        }
        if most == 0 {
            n.out[0] = Bus::quiet(1, q);
        } else {
            n.out[0].ch.truncate(most as usize);
        }
    }

    // ---- the analyser

    /// The last frames that it heard.
    pub fn wave_now(&self, id: u32) -> Vec<f32> {
        match self.nodes.get(&id).map(|n| &n.kind) {
            Some(Kind::Analyser { past, at, size, .. }) => (0..*size).map(|i| past[(*at + past.len() - *size + i) % past.len()]).collect(),
            _ => Vec::new(),
        }
    }
    /// How loud each frequency is, in decibels.
    pub fn spectrum(&mut self, id: u32) -> Vec<f32> {
        let mut re = self.wave_now(id);
        let frame = self.frame;
        let Some(Kind::Analyser { smooth, spectrum, seen, .. }) = self.nodes.get_mut(&id).map(|n| &mut n.kind) else { return Vec::new() };
        let n = re.len();
        if *seen != frame || spectrum.is_empty() {
            *seen = frame;
            for (i, v) in re.iter_mut().enumerate() {
                let x = 2.0 * PI * i as f64 / n as f64;
                *v *= (0.42 - 0.5 * cos(x) + 0.08 * cos(2.0 * x)) as f32;
            }
            let (mut re, mut im): Turned = (re.iter().map(|v| *v as f64).collect(), vec![0.0; n]);
            Fourier::new(n).run(&mut re, &mut im, false);
            spectrum.resize(n / 2, 0.0);
            for (i, s) in spectrum.iter_mut().enumerate() {
                let m = sqrt(re[i] * re[i] + im[i] * im[i]) / n as f64;
                let v = *smooth * *s as f64 + (1.0 - *smooth) * m;
                *s = if v.is_finite() { v as f32 } else { 0.0 };
            }
        }
        spectrum.iter().map(|v| if *v > 0.0 { decibels(*v as f64) as f32 } else { f32::NEG_INFINITY }).collect()
    }
}

// ---- what the nodes do with numbers

/// Adds `from` to `to`, whatever the number of their channels is (Web Audio, "Channel up-mixing and down-mixing").
pub fn mix(to: &mut [Vec<f32>], from: &[Vec<f32>], discrete: bool) {
    let (n, m) = (from.len(), to.len());
    const H: f32 = core::f32::consts::FRAC_1_SQRT_2;
    let mut add = |t: usize, f: usize, k: f32| {
        for (a, b) in to[t].iter_mut().zip(&from[f]) {
            *a += b * k;
        }
    };
    let same = n == m || discrete || !matches!((n, m), (1 | 2 | 4 | 6, 1 | 2 | 4 | 6));
    if same {
        (0..n.min(m)).for_each(|i| add(i, i, 1.0));
        return;
    }
    let l: &[(usize, usize, f32)] = match (n, m) {
        (1, 2 | 4) => &[(0, 0, 1.0), (1, 0, 1.0)],
        (1, 6) => &[(2, 0, 1.0)],
        (2, 4 | 6) => &[(0, 0, 1.0), (1, 1, 1.0)],
        (4, 6) => &[(0, 0, 1.0), (1, 1, 1.0), (4, 2, 1.0), (5, 3, 1.0)],
        (2, 1) => &[(0, 0, 0.5), (0, 1, 0.5)],
        (4, 1) => &[(0, 0, 0.25), (0, 1, 0.25), (0, 2, 0.25), (0, 3, 0.25)],
        (6, 1) => &[(0, 0, H), (0, 1, H), (0, 2, 1.0), (0, 4, 0.5), (0, 5, 0.5)],
        (4, 2) => &[(0, 0, 0.5), (0, 2, 0.5), (1, 1, 0.5), (1, 3, 0.5)],
        (6, 2) => &[(0, 0, 1.0), (0, 2, H), (0, 4, H), (1, 1, 1.0), (1, 2, H), (1, 5, H)],
        _ => &[(0, 0, 1.0), (0, 2, H), (1, 1, 1.0), (1, 2, H), (2, 4, 1.0), (3, 5, 1.0)],
    };
    l.iter().for_each(|(t, f, k)| add(*t, *f, *k));
}

/// The numbers of a filter: b0, b1, b2, a1, a2 (Web Audio, "Filters characteristics", after R. Bristow-Johnson's "Cookbook").
fn biquad(shape: u8, [f, detune, q, gain]: [f64; 4], rate: f64) -> [f64; 5] {
    let f = f * if detune == 0.0 { 1.0 } else { pow(2.0, detune / 1200.0) };
    let nyquist = rate / 2.0;
    let w = 2.0 * PI * f.clamp(0.0, nyquist) / rate;
    let a = pow(10.0, gain / 40.0);
    let (s, c) = (sin(w), cos(w));
    let (low, high) = (f <= 0.0, f >= nyquist);
    let pass = [1.0, 0.0, 0.0, 0.0, 0.0];
    let none = [0.0; 5];
    let level = |g: f64| [g, 0.0, 0.0, 0.0, 0.0];
    let aq = s / (2.0 * q);
    let aqdb = s / (2.0 * pow(10.0, q / 20.0));
    let sl = s / 2.0 * sqrt(2.0);
    let (b, d) = match shape {
        0 if high => return pass,
        0 if low => return none,
        0 => ([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], [1.0 + aqdb, -2.0 * c, 1.0 - aqdb]),
        1 if high => return none,
        1 if low => return pass,
        1 => ([(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0], [1.0 + aqdb, -2.0 * c, 1.0 - aqdb]),
        2 if low || high => return none,
        2 if q <= 0.0 => return pass,
        2 => ([aq, 0.0, -aq], [1.0 + aq, -2.0 * c, 1.0 - aq]),
        3 if high => return level(a * a),
        3 if low => return pass,
        3 => {
            let k = 2.0 * sl * sqrt(a);
            (
                [a * ((a + 1.0) - (a - 1.0) * c + k), 2.0 * a * ((a - 1.0) - (a + 1.0) * c), a * ((a + 1.0) - (a - 1.0) * c - k)],
                [(a + 1.0) + (a - 1.0) * c + k, -2.0 * ((a - 1.0) + (a + 1.0) * c), (a + 1.0) + (a - 1.0) * c - k],
            )
        }
        4 if high => return pass,
        4 if low => return level(a * a),
        4 => {
            let k = 2.0 * sl * sqrt(a);
            (
                [a * ((a + 1.0) + (a - 1.0) * c + k), -2.0 * a * ((a - 1.0) + (a + 1.0) * c), a * ((a + 1.0) + (a - 1.0) * c - k)],
                [(a + 1.0) - (a - 1.0) * c + k, 2.0 * ((a - 1.0) - (a + 1.0) * c), (a + 1.0) - (a - 1.0) * c - k],
            )
        }
        5 if low || high => return pass,
        5 if q <= 0.0 => return level(a * a),
        5 => ([1.0 + aq * a, -2.0 * c, 1.0 - aq * a], [1.0 + aq / a, -2.0 * c, 1.0 - aq / a]),
        6 if low || high => return pass,
        6 if q <= 0.0 => return none,
        6 => ([1.0, -2.0 * c, 1.0], [1.0 + aq, -2.0 * c, 1.0 - aq]),
        _ if low || high => return pass,
        _ if q <= 0.0 => return level(-1.0),
        _ => ([1.0 - aq, -2.0 * c, 1.0 + aq], [1.0 + aq, -2.0 * c, 1.0 - aq]),
    };
    [b[0] / d[0], b[1] / d[0], b[2] / d[0], d[1] / d[0], d[2] / d[0]]
}

/// How a filter changes some frequencies: (how loud, how late) for each.
pub fn biquad_response(shape: u8, v: [f64; 4], rate: f64, f: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let c = biquad(shape, v, rate);
    response(&c[..3], &[1.0, c[3], c[4]], rate, f)
}
pub fn response(b: &[f64], a: &[f64], rate: f64, f: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let at = |l: &[f64], w: f64| l.iter().enumerate().fold((0.0, 0.0), |(x, y), (k, v)| (x + v * cos(w * k as f64), y - v * sin(w * k as f64)));
    f.iter()
        .map(|f| {
            let f = *f as f64 / (rate / 2.0);
            if !(0.0..=1.0).contains(&f) {
                return (f32::NAN, f32::NAN);
            }
            let w = PI * f;
            let ((x, y), (u, v)) = (at(b, w), at(a, w));
            let d = u * u + v * v;
            let (p, q) = ((x * u + y * v) / d, (y * u - x * v) / d);
            (sqrt(p * p + q * q) as f32, atan2(q, p) as f32)
        })
        .unzip()
}

fn bend(c: &[f32], x: f32) -> f32 {
    let n = c.len();
    if n == 0 {
        return 0.0;
    }
    let v = (n - 1) as f64 / 2.0 * (x as f64 + 1.0);
    if !(v > 0.0) {
        return if v.is_nan() { 0.0 } else { c[0] };
    }
    if v >= (n - 1) as f64 {
        return c[n - 1];
    }
    let k = v as usize;
    let f = (v - k as f64) as f32;
    (1.0 - f) * c[k] + f * c[k + 1]
}

/// The curve at two or four times the rate, so that its overtones do not come back as other sounds. The filters between
/// the rates are windowed sines of 32 steps.
fn oversample(c: &[f32], x: &[f32], o: &mut [f32], times: u8, past: &mut [Vec<f32>; 4]) {
    const N: usize = 64;
    let k: Vec<f32> = (0..N)
        .map(|i| {
            let t = i as f64 - (N as f64 - 1.0) / 2.0;
            let w = 0.42 - 0.5 * cos(2.0 * PI * (i as f64 + 0.5) / N as f64) + 0.08 * cos(4.0 * PI * (i as f64 + 0.5) / N as f64);
            (sin(PI * t / 2.0) / (PI * t) * w) as f32
        })
        .collect();
    let filter = |x: &[f32], past: &mut Vec<f32>, gain: f32| -> Vec<f32> {
        past.resize(N - 1, 0.0);
        let mut all = core::mem::take(past);
        all.extend_from_slice(x);
        let y = (0..x.len()).map(|i| all[i..i + N].iter().zip(&k).map(|(a, b)| a * b).sum::<f32>() * gain).collect();
        *past = all[all.len() - (N - 1)..].to_vec();
        y
    };
    let up = |x: &[f32], past: &mut Vec<f32>| {
        let wide: Vec<f32> = x.iter().flat_map(|v| [*v, 0.0]).collect();
        filter(&wide, past, 2.0)
    };
    let down = |x: &[f32], past: &mut Vec<f32>| filter(x, past, 1.0).into_iter().step_by(2).collect::<Vec<f32>>();
    let mut y = up(x, &mut past[0]);
    if times == 4 {
        y = up(&y, &mut past[1]);
    }
    y.iter_mut().for_each(|v| *v = bend(c, *v));
    if times == 4 {
        y = down(&y, &mut past[2]);
    }
    y = down(&y, &mut past[3]);
    o.copy_from_slice(&y[..o.len()]);
}

fn spread(ch: &[Vec<f32>], i: usize, (l, r): (f64, f64), left: bool) -> (f32, f32) {
    if ch.len() == 1 {
        let x = ch[0][i] as f64;
        return ((x * l) as f32, (x * r) as f32);
    }
    let (a, b) = (ch[0][i] as f64, ch[1][i] as f64);
    if left { ((a + b * l) as f32, (b * r) as f32) } else { ((a * l) as f32, (b + a * r) as f32) }
}

type Three = [f64; 3];
fn minus(a: Three, b: Three) -> Three {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: Three, b: Three) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: Three, b: Three) -> Three {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: Three) -> Three {
    let l = sqrt(dot(a, a));
    if l == 0.0 { a } else { a.map(|x| x / l) }
}

/// Where the sound comes from, in degrees: 0 = ahead, 90 = right.
fn azimuth(at: Three, ear: &[f64; 9]) -> f64 {
    let v = unit(minus(at, [ear[0], ear[1], ear[2]]));
    if dot(v, v) == 0.0 {
        return 0.0;
    }
    let ahead = [ear[3], ear[4], ear[5]];
    let right = cross(ahead, [ear[6], ear[7], ear[8]]);
    if dot(right, right) == 0.0 {
        return 0.0;
    }
    let right = unit(right);
    let ahead = unit(ahead);
    let up = cross(right, ahead);
    let k = dot(v, up);
    let flat = unit(minus(v, up.map(|x| x * k)));
    if dot(flat, flat) == 0.0 {
        return 0.0;
    }
    let angle = |x: f64| (1.0 - x * x).max(0.0);
    let c = dot(flat, right).clamp(-1.0, 1.0);
    let mut az = atan2(sqrt(angle(c)), c) * 180.0 / PI;
    if dot(flat, ahead) < 0.0 {
        az = 360.0 - az;
    }
    if (0.0..=270.0).contains(&az) { 90.0 - az } else { 450.0 - az }
}
fn angle_gains(az: f64, mono: bool) -> (f64, f64) {
    let az = az.clamp(-180.0, 180.0);
    let az = if az < -90.0 { -180.0 - az } else if az > 90.0 { 180.0 - az } else { az };
    let x = if mono { (az + 90.0) / 180.0 } else if az <= 0.0 { (az + 90.0) / 90.0 } else { az / 90.0 };
    (cos(x * PI / 2.0), sin(x * PI / 2.0))
}
fn farness(model: u8, n: &[f64; 6], at: Three, ear: &[f64; 9]) -> f64 {
    let v = minus(at, [ear[0], ear[1], ear[2]]);
    let d = sqrt(dot(v, v));
    let (near, most, roll) = (n[0], n[1], n[2]);
    match model {
        0 => {
            let (a, b) = (near.min(most), near.max(most));
            let roll = roll.clamp(0.0, 1.0);
            if a == b { 1.0 - roll } else { 1.0 - roll * (d.clamp(a, b) - a) / (b - a) }
        }
        1 => if near == 0.0 { 0.0 } else { near / (near + roll * (d.max(near) - near)) },
        _ => if near == 0.0 { 0.0 } else { pow(d.max(near) / near, -roll) },
    }
}
fn cone(n: &[f64; 6], at: Three, to: Three, ear: &[f64; 9]) -> f64 {
    let (inner, outer, gain) = (n[3], n[4], n[5]);
    if dot(to, to) == 0.0 || (inner == 360.0 && outer == 360.0) {
        return 1.0;
    }
    let v = unit(minus([ear[0], ear[1], ear[2]], at));
    let c = dot(v, unit(to)).clamp(-1.0, 1.0);
    let a = atan2(sqrt((1.0 - c * c).max(0.0)), c).abs() * 180.0 / PI;
    let (i, o) = (inner.abs() / 2.0, outer.abs() / 2.0);
    if a <= i {
        1.0
    } else if a >= o {
        gain
    } else {
        let x = (a - i) / (o - i);
        (1.0 - x) + gain * x
    }
}

/// The compressor of the standard: a look ahead of 6 ms, a curve with a soft knee, a gain that follows it.
#[allow(clippy::too_many_arguments)]
fn compress([threshold, knee, ratio, attack, release]: [f64; 5], b: &Bus, line: &mut [Vec<f32>], at: &mut usize, out: &mut Bus, gain: &mut f64, metering: &mut f64, rate: f64) {
    let linear = |db: f64| pow(10.0, db / 20.0);
    let t = linear(threshold);
    // The curve: straight up to the threshold, bent over the knee (found so that it ends with the right slope), then 1 / ratio.
    let bent = |x: f64, k: f64| if x < t { x } else { t + (1.0 - exp(-k * (x - t))) / k };
    let end = linear(threshold + knee);
    let slope = |k: f64| {
        let (x1, x2) = (end, end * 1.001);
        (decibels(bent(x2, k)) - decibels(bent(x1, k))) / (decibels(x2) - decibels(x1))
    };
    let mut k = 5.0;
    if knee > 0.0 {
        let (mut a, mut c) = (0.1, 10000.0);
        for _ in 0..15 {
            k = sqrt(a * c);
            if slope(k) < 1.0 / ratio { c = k } else { a = k }
        }
    }
    let top = if knee > 0.0 { decibels(bent(end, k)) } else { threshold };
    let curve = |x: f64| {
        if x < t {
            x
        } else if x < end && knee > 0.0 {
            bent(x, k)
        } else {
            linear(top + (decibels(x) - threshold - knee) / ratio)
        }
    };
    let makeup = pow(1.0 / curve(1.0), 0.6);
    let long = line[0].len();
    let q = out.ch[0].len();
    let attack = attack.max(0.001);
    for i in 0..q {
        let mut x = 0.0f64;
        for c in &b.ch {
            x = x.max(if b.silent { 0.0 } else { c[i].abs() as f64 });
        }
        let want = if x < 1e-9 { 1.0 } else { curve(x) / x };
        // Down as fast as `attack` says, up as slowly as `release` does.
        let speed = if want < *gain { attack } else { release.max(0.001) };
        *gain += (want - *gain) * (1.0 - exp(-1.0 / (speed * rate)));
        let g = (*gain * makeup) as f32;
        for (k, (l, o)) in line.iter_mut().zip(out.ch.iter_mut()).enumerate() {
            o[i] = l[*at] * g;
            l[*at] = if b.silent { 0.0 } else { b.ch.get(k).or(b.ch.first()).map_or(0.0, |c| c[i]) };
        }
        *at = (*at + 1) % long;
    }
    *metering = decibels(gain.max(1e-9)).min(0.0);
}

fn make_echo(s: &Sound, normal: bool, q: usize, rate: f64) -> Echo {
    let size = (2 * q).next_power_of_two();
    let f = Fourier::new(size);
    let mut scale = 1.0;
    if normal {
        let (n, len) = (s.ch.len() as f64, s.ch[0].len() as f64);
        let power: f64 = s.ch.iter().flatten().map(|v| *v as f64 * *v as f64).sum();
        let p = sqrt(power / (n * len).max(1.0)).max(0.000125);
        scale = 1.0 / p * 0.00125 * if s.rate > 0.0 { 44100.0 / s.rate } else { 1.0 };
        if s.ch.len() == 4 {
            scale *= 0.5;
        }
    }
    let _ = rate;
    let parts: Vec<Vec<Turned>> = s
        .ch
        .iter()
        .map(|c| {
            c.chunks(q)
                .map(|p| {
                    let (mut re, mut im) = (vec![0.0; size], vec![0.0; size]);
                    for (a, b) in re.iter_mut().zip(p) {
                        *a = *b as f64 * scale;
                    }
                    f.run(&mut re, &mut im, false);
                    (re, im)
                })
                .collect()
        })
        .collect();
    Echo { channels: s.ch.len(), parts, f, past: Vec::new(), last: Vec::new(), at: 0, tail: 0 }
}

fn resound(e: &mut Echo, b: &Bus, out: &mut Bus, q: usize) {
    let n = e.f.n;
    let blocks = e.parts.first().map_or(1, Vec::len).max(1);
    let chans = b.ch.len().clamp(1, 2).max(e.past.len());
    while e.past.len() < chans {
        // (One channel that becomes two: both have heard the same.)
        let (p, l) = match e.past.first() {
            Some(p) => (p.clone(), e.last[0].clone()),
            None => (vec![(vec![0.0; n], vec![0.0; n]); blocks], vec![0.0; n - q]),
        };
        e.past.push(p);
        e.last.push(l);
    }
    e.at = (e.at + blocks - 1) % blocks;
    for c in 0..chans {
        let x = b.ch.get(c).or(b.ch.first());
        let mut now = e.last[c].clone();
        match x {
            Some(x) if !b.silent => now.extend_from_slice(x),
            _ => now.resize(n, 0.0),
        }
        let (mut re, mut im): Turned = (now.iter().map(|v| *v as f64).collect(), vec![0.0; n]);
        e.last[c] = now[q..].to_vec();
        e.f.run(&mut re, &mut im, false);
        e.past[c][e.at] = (re, im);
    }
    let one = |input: usize, answer: usize| -> Vec<f32> {
        let (mut re, mut im) = (vec![0.0f64; n], vec![0.0f64; n]);
        for (k, (pr, pi)) in e.parts[answer].iter().enumerate() {
            let (xr, xi) = &e.past[input][(e.at + k) % blocks];
            for j in 0..n {
                re[j] += xr[j] * pr[j] - xi[j] * pi[j];
                im[j] += xr[j] * pi[j] + xi[j] * pr[j];
            }
        }
        e.f.run(&mut re, &mut im, true);
        re[n - q..].iter().map(|v| *v as f32).collect()
    };
    // Which input goes through which channel of the answer, for each output.
    let ways: &[&[(usize, usize)]] = match (chans, e.channels) {
        (1, 1) => &[&[(0, 0)]],
        (1, 2) => &[&[(0, 0)], &[(0, 1)]],
        (1, _) => &[&[(0, 0), (0, 2)], &[(0, 1), (0, 3)]],
        (_, 1) => &[&[(0, 0)], &[(1, 0)]],
        (_, 2) => &[&[(0, 0)], &[(1, 1)]],
        _ => &[&[(0, 0), (1, 2)], &[(0, 1), (1, 3)]],
    };
    out.ch.clear();
    out.silent = false;
    for w in ways {
        let mut o = vec![0.0; q];
        for (i, a) in w.iter() {
            o.iter_mut().zip(one(*i, *a)).for_each(|(x, y)| *x += y);
        }
        out.ch.push(o);
    }
}

// ---- files

/// The sound in a file this engine decodes itself (`cyber_media`: WAV of every usual kind, FLAC, Ogg Vorbis); `None` = not one of
/// those, or broken before the first sample.
pub fn own(b: &[u8]) -> Option<Sound> {
    let s = cyber_media::decode(b, cyber_media::Limit::default())?;
    Some(Sound { rate: s.rate as f64, ch: s.to_f32() })
}

/// The same sound at another rate: windowed sines, narrow enough for the slower of the two.
pub fn at_rate(s: &Sound, rate: f64) -> Sound {
    if s.rate == rate || s.ch.is_empty() {
        return Sound { ch: s.ch.clone(), rate };
    }
    const HALF: f64 = 16.0;
    let step = s.rate / rate;
    let narrow = (1.0 / step).min(1.0);
    let reach = HALF / narrow;
    let n = ceil(s.ch[0].len() as f64 / step - 1e-9) as usize;
    let n = n.min(1 << 28);
    let ch = s.ch.iter().map(|c| {
        (0..n).map(|i| {
            let x = i as f64 * step;
            let (a, b) = (ceil(x - reach).max(0.0) as usize, (floor(x + reach).max(0.0) as usize).min(c.len().saturating_sub(1)));
            let mut sum = 0.0;
            for (k, v) in c.iter().enumerate().take(b + 1).skip(a) {
                let d = k as f64 - x;
                let w = if d.abs() < 1e-9 { narrow } else { sin(PI * d * narrow) / (PI * d) } * (0.5 + 0.5 * cos(PI * d / reach));
                sum += *v as f64 * w;
            }
            sum as f32
        }).collect()
    });
    Sound { ch: ch.collect(), rate }
}

/// The overtones of the simple waves (Web Audio, "Oscillator coefficients"): 1 = square, 2 = sawtooth, 3 = triangle.
pub fn simple_wave(kind: u8) -> Wave {
    let n = TURN / 2;
    let mut im = vec![0.0f32; n];
    for (k, v) in im.iter_mut().enumerate().skip(1) {
        let x = k as f64;
        let sign = |b: bool| if b { 1.0 } else { -1.0 };
        *v = match kind {
            1 => if k % 2 == 1 { 4.0 / (x * PI) } else { 0.0 },
            2 => sign(k % 2 == 1) * 2.0 / (x * PI),
            _ => if k % 2 == 1 { sign(k % 4 == 1) * 8.0 / (x * x * PI * PI) } else { 0.0 },
        } as f32;
    }
    Wave::new(&vec![0.0; n], &im, true, kind == 0)
}

