//! WebGL 1 and 2, drawn by the processor. Here: the state of a context and the rules of its functions
//! (WebGL 1.0 and 2.0 Specifications; OpenGL ES 2.0 and 3.0). The script's side is `js/87-webgl.js`.
//!
//! `lex.rs` → `glsl.rs` (the shader language) → `run.rs` (its machine); `texture.rs` (pictures), `raster.rs` (pixels),
//! `program.rs` (two shaders together), `draw.rs` (one draw call).

mod draw;
mod glsl;
mod lex;
mod program;
mod raster;
mod run;
mod texture;

use crate::desen::Picture;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use cyber_js::HostValue as V;
use program::Program;
use raster::{Side, State};
use texture::{Format, Image, Kind, Look, Store};

pub const POINT_MAX: f32 = 1024.0;
const TEXTURE_MAX: i32 = 8192;
const VOLUME_MAX: i32 = 2048;
const ATTRIBS: usize = 16;
const UNITS: usize = 32;
const VARYINGS: i32 = 30;
const UNIFORMS: i32 = 1024;
const BUFFERS: usize = 8;
const BLOCKS: usize = 24;
const CAPTURES: usize = 4;
/// All the pictures and buffers of a context together.
const MEMORY: usize = 768 << 20;

/// The limits as shaders see them.
pub const LIMITS: &[(&str, i32)] = &[
    ("gl_MaxVertexAttribs", ATTRIBS as i32),
    ("gl_MaxVertexUniformVectors", UNIFORMS),
    ("gl_MaxVaryingVectors", VARYINGS),
    ("gl_MaxVertexTextureImageUnits", 16),
    ("gl_MaxCombinedTextureImageUnits", UNITS as i32),
    ("gl_MaxTextureImageUnits", 16),
    ("gl_MaxFragmentUniformVectors", UNIFORMS),
    ("gl_MaxDrawBuffers", BUFFERS as i32),
    ("gl_MaxVertexOutputVectors", VARYINGS),
    ("gl_MaxFragmentInputVectors", VARYINGS),
    ("gl_MinProgramTexelOffset", -8),
    ("gl_MaxProgramTexelOffset", 7),
];

const BAD_ENUM: u32 = 0x0500;
const BAD_VALUE: u32 = 0x0501;
const BAD_OPERATION: u32 = 0x0502;
const NO_MEMORY: u32 = 0x0505;
const BAD_FRAMEBUFFER: u32 = 0x0506;
const LOST: u32 = 0x9242;

const COMPLETE: u32 = 0x8CD5;

macro_rules! ops {
    ($($name:ident),* $(,)?) => {
        #[allow(non_camel_case_types)]
        #[derive(Clone, Copy, PartialEq, Debug)]
        pub enum Op { $($name),* }
        const OPS: &[Op] = &[$(Op::$name),*];
        /// In the order of their numbers.
        pub const NAMES: &[&str] = &[$(stringify!($name)),*];
    };
}
ops!(
    activeTexture, attachShader, bindAttribLocation, bindBuffer, bindBufferRange, bindFramebuffer, bindRenderbuffer, bindSampler, bindTexture, bindTransformFeedback, bindVertexArray, beginQuery, beginTransformFeedback, blendColor,
    blendEquationSeparate, blendFuncSeparate, blitFramebuffer, bufferData, bufferSubData, checkFramebufferStatus, clear, clearBuffer, clearColor, clearDepth, clearStencil, clientWaitSync, colorMask, compileShader, compressedTex, copyBufferSubData,
    copyTexImage2D, copyTexSub, create, cullFace, delete, depthFunc, depthMask, depthRange, detachShader, disable, draw, drawBuffers, drawingSize, enable, enableAttrib, endQuery, endTransformFeedback, extension, fenceSync, framebufferRenderbuffer,
    framebufferTexture, frontFace, generateMipmap, getActiveAttrib, getActiveUniform, getActiveUniformBlockName, getActiveUniformBlockParameter, getActiveUniforms, getAttachedShaders, getAttribLocation, getBufferParameter, getBufferSubData, getError,
    getFragDataLocation, getFramebufferAttachmentParameter, getIndexedParameter, getInternalformatParameter, getParameter, getProgramInfoLog, getProgramParameter, getQuery, getQueryParameter, getRenderbufferParameter, getSamplerParameter, getShaderInfoLog,
    getShaderParameter, getShaderSource, getSyncParameter, getTexParameter, getTransformFeedbackVarying, getUniform, getUniformBlockIndex, getUniformIndices, getUniformLocation, getVertexAttrib, hint, invalidate, is, lineWidth, linkProgram, lose,
    pauseTransformFeedback, pixelStorei, polygonOffset, readBuffer, readPixels, renderbufferStorage, restore, sampleCoverage, samplerParameter, say, scissor, shaderSource, stencilFuncSeparate, stencilMaskSeparate, stencilOpSeparate, tex, texParameter,
    texStorage, transformFeedbackVaryings, uniform, uniformBlockBinding, useProgram, validateProgram, vertexAttrib, vertexAttribDivisor, vertexAttribPointer, viewport, waitSync,
);

/// The kinds of objects, by their number in `create`, `delete`, `is`.
const BUFFER: u32 = 0;
const FRAMEBUFFER: u32 = 1;
const PROGRAM: u32 = 2;
const RENDERBUFFER: u32 = 3;
const SHADER: u32 = 4;
const TEXTURE: u32 = 5;
const QUERY: u32 = 6;
const SAMPLER: u32 = 7;
const SYNC: u32 = 8;
const FEEDBACK: u32 = 9;
// (10 = vertex arrays.)

#[derive(Default)]
struct Buffer {
    data: Vec<u8>,
    usage: u32,
    /// 0 = never bound, 1 = for elements, 2 = for anything else
    role: u8,
    deleted: bool,
}

struct Texture {
    target: u32,
    faces: Vec<Vec<Image>>,
    look: Look,
    base: u32,
    last: u32,
    /// Made by `texStorage`: so many levels.
    fixed: Option<u32>,
    deleted: bool,
}

struct Renderbuffer {
    image: Image,
    internal: u32,
    samples: u32,
    bound: bool,
    deleted: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Attached {
    /// 0 = nothing, 1 = a renderbuffer, 2 = a texture
    kind: u8,
    id: u32,
    level: u32,
    face: u32,
    layer: u32,
}
const DEPTH_AT: usize = 16;
const STENCIL_AT: usize = 17;

struct Framebuffer {
    at: [Attached; 18],
    draw: Vec<u32>,
    read: u32,
    bound: bool,
}

struct Shader {
    fragment: bool,
    source: String,
    compiled: Option<alloc::rc::Rc<glsl::Shader>>,
    tried: bool,
    log: String,
    deleted: bool,
}

#[derive(Clone, Copy)]
struct Attrib {
    on: bool,
    size: u32,
    kind: u32,
    normalized: bool,
    whole: bool,
    stride: u32,
    offset: u32,
    buffer: u32,
    divisor: u32,
}
impl Default for Attrib {
    fn default() -> Attrib {
        Attrib { on: false, size: 4, kind: texture::FLOAT, normalized: false, whole: false, stride: 0, offset: 0, buffer: 0, divisor: 0 }
    }
}

#[derive(Clone, Default)]
struct Vertices {
    at: [Attrib; ATTRIBS],
    elements: u32,
    bound: bool,
}

struct Sampler {
    look: Look,
}

#[derive(Default)]
struct Query {
    target: u32,
    result: u64,
    ready: bool,
}

#[derive(Default, Clone)]
struct Feedback {
    bound: bool,
    buffers: [(u32, u32, u32); CAPTURES],
    active: bool,
    paused: bool,
    mode: u32,
    program: u32,
    /// How many vertices have been written.
    written: u32,
}

#[derive(Clone, Copy)]
struct Pack {
    alignment: u32,
    row: u32,
    height: u32,
    skip_pixels: u32,
    skip_rows: u32,
    skip_images: u32,
}

pub struct Gl {
    v2: bool,
    pub alpha: bool,
    pub premultiplied: bool,
    pub preserve: bool,
    errors: BTreeSet<u32>,
    lost: bool,
    next: u32,
    extensions: BTreeSet<&'static str>,
    buffers: BTreeMap<u32, Buffer>,
    textures: BTreeMap<u32, Texture>,
    renderbuffers: BTreeMap<u32, Renderbuffer>,
    framebuffers: BTreeMap<u32, Framebuffer>,
    shaders: BTreeMap<u32, Shader>,
    programs: BTreeMap<u32, Program>,
    arrays: BTreeMap<u32, Vertices>,
    samplers: BTreeMap<u32, Sampler>,
    queries: BTreeMap<u32, Query>,
    syncs: BTreeSet<u32>,
    feedbacks: BTreeMap<u32, Feedback>,
    /// By target: ARRAY_BUFFER, COPY_READ, COPY_WRITE, PIXEL_PACK, PIXEL_UNPACK, UNIFORM, TRANSFORM_FEEDBACK.
    bound: BTreeMap<u32, u32>,
    blocks: [(u32, u32, u32); BLOCKS],
    array: u32,
    program: u32,
    unit: usize,
    /// 2D, cube, 3D, layers
    units: [[u32; 4]; UNITS],
    unit_samplers: [u32; UNITS],
    draw_to: u32,
    read_from: u32,
    renderbuffer: u32,
    feedback: u32,
    /// any samples, primitives written
    running: [u32; 2],
    generic: [([u32; 4], glsl::Base); ATTRIBS],
    state: State,
    clear_color: [f32; 4],
    clear_depth: f32,
    clear_stencil: i32,
    caps: BTreeSet<u32>,
    cull: u32,
    offset: [f32; 2],
    scissor: [i32; 4],
    coverage: (f32, bool),
    hints: BTreeMap<u32, u32>,
    unpack: Pack,
    pack: Pack,
    flip: bool,
    premultiply: bool,
    convert: u32,
    back: Image,
    back_depth: Option<Image>,
    back_draw: u32,
    back_read: u32,
    memory: usize,
    srgb: Vec<f32>,
    /// Something was drawn on the canvas since `show`.
    fresh: bool,
    /// The canvas was shown: what is on it goes away before the next drawing.
    shown: bool,
    /// Work to be paid by the script.
    pub work: u64,
}

const EXTENSIONS_1: &[&str] = &[
    "ANGLE_instanced_arrays", "EXT_blend_minmax", "EXT_color_buffer_half_float", "EXT_float_blend", "EXT_frag_depth", "EXT_sRGB", "EXT_shader_texture_lod", "EXT_texture_filter_anisotropic", "OES_element_index_uint", "OES_fbo_render_mipmap",
    "OES_standard_derivatives", "OES_texture_float", "OES_texture_float_linear", "OES_texture_half_float", "OES_texture_half_float_linear", "OES_vertex_array_object", "WEBGL_color_buffer_float", "WEBGL_compressed_texture_s3tc",
    "WEBGL_compressed_texture_s3tc_srgb", "WEBGL_debug_renderer_info", "WEBGL_debug_shaders", "WEBGL_depth_texture", "WEBGL_draw_buffers", "WEBGL_lose_context", "WEBGL_multi_draw",
];
const EXTENSIONS_2: &[&str] = &[
    "EXT_color_buffer_float", "EXT_color_buffer_half_float", "EXT_float_blend", "EXT_texture_filter_anisotropic", "OES_texture_float_linear", "WEBGL_compressed_texture_s3tc", "WEBGL_compressed_texture_s3tc_srgb", "WEBGL_debug_renderer_info",
    "WEBGL_debug_shaders", "WEBGL_lose_context", "WEBGL_multi_draw",
];

fn num(a: &[V], i: usize) -> f64 {
    match a.get(i) {
        Some(V::Number(n)) => *n,
        Some(V::Bool(b)) => *b as u8 as f64,
        _ => 0.0,
    }
}
fn text(a: &[V], i: usize) -> &str {
    match a.get(i) {
        Some(V::String(s)) => s,
        _ => "",
    }
}
fn data(a: &[V], i: usize) -> Option<&[u8]> {
    match a.get(i) {
        Some(V::Bytes(b)) => Some(b),
        _ => None,
    }
}
fn n(x: impl Into<f64>) -> V {
    V::Number(x.into())
}
fn list<T: Into<f64>>(l: impl IntoIterator<Item = T>) -> V {
    V::List(l.into_iter().map(n).collect())
}

impl Gl {
    /// `flags`: alpha, depth, stencil, premultiplied, preserve.
    pub fn new(v2: bool, w: u32, h: u32, flags: [bool; 5]) -> Gl {
        let side = Side { func: 0x0207, reference: 0, mask: u32::MAX, write: u32::MAX, ops: [0x1E00; 3] };
        let mut g = Gl {
            v2,
            alpha: flags[0],
            premultiplied: flags[3],
            preserve: flags[4],
            errors: BTreeSet::new(),
            lost: false,
            next: 1,
            extensions: BTreeSet::new(),
            buffers: BTreeMap::new(),
            textures: BTreeMap::new(),
            renderbuffers: BTreeMap::new(),
            framebuffers: BTreeMap::new(),
            shaders: BTreeMap::new(),
            programs: BTreeMap::new(),
            arrays: BTreeMap::from([(0, Vertices::default())]),
            samplers: BTreeMap::new(),
            queries: BTreeMap::new(),
            syncs: BTreeSet::new(),
            feedbacks: BTreeMap::from([(0, Feedback::default())]),
            bound: BTreeMap::new(),
            blocks: [(0, 0, 0); BLOCKS],
            array: 0,
            program: 0,
            unit: 0,
            units: [[0; 4]; UNITS],
            unit_samplers: [0; UNITS],
            draw_to: 0,
            read_from: 0,
            renderbuffer: 0,
            feedback: 0,
            running: [0; 2],
            generic: [([0, 0, 0, 1.0f32.to_bits()], glsl::Base::F); ATTRIBS],
            state: State {
                viewport: [0, 0, w as i32, h as i32],
                scissor: None,
                range: [0.0, 1.0],
                depth_test: false,
                depth_write: true,
                depth_func: 0x0201,
                stencil_test: false,
                stencil: [side; 2],
                blend: false,
                factors: [1, 0, 1, 0],
                equations: [0x8006; 2],
                constant: [0.0; 4],
                color_mask: [true; 4],
                cull: None,
                clockwise: false,
                offset: None,
                line_width: 1.0,
            },
            clear_color: [0.0; 4],
            clear_depth: 1.0,
            clear_stencil: 0,
            caps: BTreeSet::from([0x0BD0]),
            cull: 0x0405,
            offset: [0.0; 2],
            scissor: [0, 0, w as i32, h as i32],
            coverage: (1.0, false),
            hints: BTreeMap::from([(0x8192, 0x1100)]),
            unpack: Pack { alignment: 4, row: 0, height: 0, skip_pixels: 0, skip_rows: 0, skip_images: 0 },
            pack: Pack { alignment: 4, row: 0, height: 0, skip_pixels: 0, skip_rows: 0, skip_images: 0 },
            flip: false,
            premultiply: false,
            convert: 0x9244,
            back: Image::empty(),
            back_depth: match (flags[1], flags[2]) {
                (true, true) => Some(0x88F0),
                (true, false) => Some(0x81A6),
                (false, true) => Some(0x8D48),
                _ => None,
            }
            .and_then(texture::sized)
            .map(|f| Image::new(f, 1, 1, 1)),
            back_draw: 0x0405,
            back_read: 0x0405,
            memory: 0,
            srgb: (0..256).map(|i| texture::from_srgb(i as f32 / 255.0)).collect(),
            fresh: true,
            shown: false,
            work: 0,
        };
        g.resize(w, h);
        g
    }

    /// The canvas has another size, and is empty.
    pub fn resize(&mut self, w: u32, h: u32) {
        let (w, h) = (w.clamp(1, TEXTURE_MAX as u32), h.clamp(1, TEXTURE_MAX as u32));
        let f = texture::sized(if self.alpha { texture::RGBA8 } else { 0x8051 }).unwrap_or(&texture::FORMATS[0]);
        self.back = Image::new(f, w, h, 1);
        if let Some(d) = &mut self.back_depth {
            *d = Image::new(d.format, w, h, 1);
            if let Store::Depth(v) = &mut d.store {
                v.fill(1.0);
            }
        }
        self.fresh = true;
        self.shown = false;
    }

    /// What is on the canvas, if it changed: rows from the top down, colours multiplied by alpha.
    pub fn show(&mut self, to: &mut Picture) {
        if !core::mem::take(&mut self.fresh) || to.w == 0 || to.h == 0 {
            return;
        }
        let Store::Bytes(v) = &self.back.store else { return };
        let w = self.back.w as usize;
        for (row, line) in v.chunks_exact(w).rev().zip(to.px.chunks_mut(to.w as usize)) {
            for (p, o) in row.iter().zip(line) {
                *o = match (self.alpha, self.premultiplied) {
                    (false, _) => [p[0], p[1], p[2], 255],
                    (true, true) => [p[0].min(p[3]), p[1].min(p[3]), p[2].min(p[3]), p[3]],
                    _ => {
                        let m = |c: u8| ((c as u32 * p[3] as u32 + 127) / 255) as u8;
                        [m(p[0]), m(p[1]), m(p[2]), p[3]]
                    }
                };
            }
        }
    }
    pub fn is_fresh(&self) -> bool {
        self.fresh
    }
    pub fn extensions(&self) -> &'static [&'static str] {
        if self.v2 { EXTENSIONS_2 } else { EXTENSIONS_1 }
    }
    /// `tex` with a picture of the page (its colours are multiplied by its alpha).
    pub fn picture(&mut self, a: &[V], p: &Picture) {
        let multiplied = core::mem::take(&mut self.premultiply);
        let bytes = if multiplied { p.px.iter().flatten().copied().collect() } else { p.bytes() };
        let mut a = a.to_vec();
        a.truncate(14);
        a.extend([V::Bytes(bytes), n(2), n(p.w), n(p.h)]);
        let _ = self.call(Op::tex as u32, &a);
        self.premultiply = multiplied;
    }
    /// What is on the canvas goes away.
    pub fn erase(&mut self) {
        let (w, h) = (self.back.w, self.back.h);
        self.resize(w, h);
    }
    /// The page has put the canvas on the screen.
    pub fn was_shown(&mut self) {
        self.shown = !self.preserve;
    }
    /// Before anything reads or writes the canvas itself.
    fn begin_back(&mut self) {
        if core::mem::take(&mut self.shown) {
            let (w, h) = (self.back.w, self.back.h);
            self.resize(w, h);
        }
    }

    fn fail(&mut self, e: u32) -> V {
        self.errors.insert(e);
        V::Null
    }
    fn has(&self, e: &str) -> bool {
        self.extensions.contains(e)
    }

    pub fn call(&mut self, op: u32, a: &[V]) -> V {
        let Some(op) = OPS.get(op as usize).copied() else { return V::Undefined };
        if self.lost {
            return match op {
                Op::getError => match self.errors.pop_first() {
                    Some(e) => n(e),
                    None => n(0),
                },
                Op::restore => {
                    self.lost = false;
                    V::Bool(true)
                }
                Op::lose => self.fail(BAD_OPERATION),
                Op::checkFramebufferStatus => n(0x8CDDu32),
                Op::is => V::Bool(false),
                Op::getAttribLocation | Op::getFragDataLocation => n(-1),
                Op::clientWaitSync => n(0x911Du32),
                Op::getUniformBlockIndex => n(u32::MAX),
                _ => V::Null,
            };
        }
        self.run(op, a).unwrap_or_else(|e| self.fail(e))
    }

    #[inline(never)]
    fn run(&mut self, op: Op, a: &[V]) -> Result<V, u32> {
        let i = |k: usize| num(a, k) as i32;
        let u = |k: usize| num(a, k) as u32;
        let f = |k: usize| num(a, k) as f32;
        let b = |k: usize| num(a, k) != 0.0;
        // A distance in bytes: never less than 0.
        let far = |k: usize| if num(a, k) < 0.0 { Err(BAD_VALUE) } else { Ok(num(a, k).min(u32::MAX as f64) as u32) };
        match op {
            Op::activeTexture => {
                let k = u(0).wrapping_sub(0x84C0) as usize;
                if k >= UNITS {
                    return Err(BAD_ENUM);
                }
                self.unit = k;
            }
            Op::attachShader => {
                let frag = self.shaders.get(&u(1)).ok_or(BAD_VALUE)?.fragment;
                let p = self.programs.get_mut(&u(0)).ok_or(BAD_VALUE)?;
                let slot = &mut p.shaders[frag as usize];
                if *slot != 0 {
                    return Err(BAD_OPERATION);
                }
                *slot = u(1);
            }
            Op::detachShader => {
                let p = self.programs.get_mut(&u(0)).ok_or(BAD_VALUE)?;
                let Some(s) = p.shaders.iter_mut().find(|s| **s == u(1) && u(1) != 0) else { return Err(BAD_OPERATION) };
                *s = 0;
                self.forget_shader(u(1));
            }
            Op::bindAttribLocation => {
                if u(1) as usize >= ATTRIBS {
                    return Err(BAD_VALUE);
                }
                if text(a, 2).starts_with("gl_") || text(a, 2).starts_with("webgl_") || text(a, 2).starts_with("_webgl_") {
                    return Err(BAD_OPERATION);
                }
                let p = self.programs.get_mut(&u(0)).ok_or(BAD_VALUE)?;
                p.asked.insert(text(a, 2).to_string(), u(1));
            }
            Op::bindBuffer => {
                self.buffer_target(u(0))?;
                self.role(u(0), u(1))?;
                if u(0) == 0x8893 {
                    if let Some(v) = self.arrays.get_mut(&self.array) {
                        v.elements = u(1);
                    }
                } else {
                    self.bound.insert(u(0), u(1));
                }
            }
            // (target, index, buffer, offset, size; size -1 = all of it)
            Op::bindBufferRange => {
                let k = u(1) as usize;
                let most = match u(0) {
                    0x8A11 => BLOCKS,
                    0x8C8E => CAPTURES,
                    _ => return Err(BAD_ENUM),
                };
                if k >= most || (num(a, 4) != -1.0 && u(2) != 0 && (num(a, 4) <= 0.0 || num(a, 3) < 0.0)) {
                    return Err(BAD_VALUE);
                }
                let align = if u(0) == 0x8A11 { 4 } else { 4 };
                if u(3) % align != 0 || (u(0) == 0x8C8E && num(a, 4) > 0.0 && u(4) % 4 != 0) {
                    return Err(BAD_VALUE);
                }
                if u(0) == 0x8C8E && self.feedbacks.get(&self.feedback).is_some_and(|f| f.active) {
                    return Err(BAD_OPERATION);
                }
                self.role(u(0), u(2))?;
                self.bound.insert(u(0), u(2));
                let v = (u(2), u(3), if num(a, 4) < 0.0 { u32::MAX } else { u(4) });
                if u(0) == 0x8A11 {
                    self.blocks[k] = v;
                } else if let Some(f) = self.feedbacks.get_mut(&self.feedback) {
                    f.buffers[k] = v;
                }
            }
            Op::bindFramebuffer => {
                if u(1) != 0 {
                    self.framebuffers.get_mut(&u(1)).ok_or(BAD_OPERATION)?.bound = true;
                }
                match u(0) {
                    0x8D40 => (self.draw_to, self.read_from) = (u(1), u(1)),
                    0x8CA9 if self.v2 => self.draw_to = u(1),
                    0x8CA8 if self.v2 => self.read_from = u(1),
                    _ => return Err(BAD_ENUM),
                }
            }
            Op::bindRenderbuffer => {
                if u(0) != 0x8D41 {
                    return Err(BAD_ENUM);
                }
                if u(1) != 0 {
                    self.renderbuffers.get_mut(&u(1)).filter(|r| !r.deleted).ok_or(BAD_OPERATION)?.bound = true;
                }
                self.renderbuffer = u(1);
            }
            Op::bindSampler => {
                if u(0) as usize >= UNITS {
                    return Err(BAD_VALUE);
                }
                if u(1) != 0 && !self.samplers.contains_key(&u(1)) {
                    return Err(BAD_OPERATION);
                }
                self.unit_samplers[u(0) as usize] = u(1);
            }
            Op::bindTexture => {
                let k = self.texture_place(u(0))?;
                if u(1) != 0 {
                    let t = self.textures.get_mut(&u(1)).filter(|t| !t.deleted).ok_or(BAD_OPERATION)?;
                    if t.target != 0 && t.target != u(0) {
                        return Err(BAD_OPERATION);
                    }
                    if t.target == 0 {
                        t.target = u(0);
                        t.faces = vec![Vec::new(); if u(0) == 0x8513 { 6 } else { 1 }];
                    }
                }
                self.units[self.unit][k] = u(1);
            }
            Op::bindTransformFeedback => {
                if u(0) != 0x8E22 {
                    return Err(BAD_ENUM);
                }
                if self.feedbacks.get(&self.feedback).is_some_and(|f| f.active && !f.paused) {
                    return Err(BAD_OPERATION);
                }
                self.feedbacks.get_mut(&u(1)).ok_or(BAD_OPERATION)?.bound = true;
                self.feedback = u(1);
            }
            Op::bindVertexArray => {
                self.arrays.get_mut(&u(0)).ok_or(BAD_OPERATION)?.bound = true;
                self.array = u(0);
            }
            Op::beginQuery | Op::endQuery | Op::getQuery => {
                let k = match u(0) {
                    0x8C2F | 0x8D6A => 0,
                    0x8C88 => 1,
                    _ => return Err(BAD_ENUM),
                };
                match op {
                    Op::beginQuery => {
                        let q = self.queries.get_mut(&u(1)).ok_or(BAD_OPERATION)?;
                        if self.running[k] != 0 || (q.target != 0 && q.target != u(0)) {
                            return Err(BAD_OPERATION);
                        }
                        *q = Query { target: u(0), result: 0, ready: false };
                        self.running[k] = u(1);
                    }
                    Op::endQuery => {
                        let q = core::mem::take(&mut self.running[k]);
                        self.queries.get_mut(&q).filter(|q| q.target == u(0)).ok_or(BAD_OPERATION)?.ready = true;
                    }
                    _ => {
                        if u(1) != 0x8865 {
                            return Err(BAD_ENUM);
                        }
                        let q = self.running[k];
                        return Ok(if self.queries.get(&q).is_some_and(|x| x.target == u(0)) { n(q) } else { V::Null });
                    }
                }
            }
            Op::getQueryParameter => {
                let q = self.queries.get(&u(0)).filter(|q| q.target != 0 && !self.running.contains(&u(0))).ok_or(BAD_OPERATION)?;
                return match u(1) {
                    0x8866 => Ok(n(if q.target == 0x8C88 { q.result as f64 } else { (q.result > 0) as u8 as f64 })),
                    0x8867 => Ok(V::Bool(q.ready)),
                    _ => Err(BAD_ENUM),
                };
            }
            Op::beginTransformFeedback => {
                if !matches!(u(0), 0 | 1 | 4) {
                    return Err(BAD_ENUM);
                }
                let p = self.programs.get(&self.program).and_then(|p| p.linked.as_ref()).ok_or(BAD_OPERATION)?;
                let need = p.captured_buffers();
                let program = self.program;
                let t = self.feedbacks.get_mut(&self.feedback).ok_or(BAD_OPERATION)?;
                if t.active || need == 0 || t.buffers[..need.min(CAPTURES)].iter().any(|b| b.0 == 0) {
                    return Err(BAD_OPERATION);
                }
                (t.active, t.paused, t.mode, t.written, t.program) = (true, false, u(0), 0, program);
            }
            Op::endTransformFeedback => {
                let t = self.feedbacks.get_mut(&self.feedback).filter(|f| f.active).ok_or(BAD_OPERATION)?;
                (t.active, t.paused) = (false, false);
            }
            Op::pauseTransformFeedback => {
                let t = self.feedbacks.get_mut(&self.feedback).filter(|f| f.active && f.paused != b(0)).ok_or(BAD_OPERATION)?;
                t.paused = b(0);
            }
            Op::blendColor => self.state.constant = [f(0), f(1), f(2), f(3)].map(|v| if self.v2 { v } else { v.clamp(0.0, 1.0) }),
            Op::blendEquationSeparate => {
                let fine = |e: u32| matches!(e, 0x8006 | 0x800A | 0x800B) || (matches!(e, 0x8007 | 0x8008) && (self.v2 || self.has("EXT_blend_minmax")));
                if !fine(u(0)) || !fine(u(1)) {
                    return Err(BAD_ENUM);
                }
                self.state.equations = [u(0), u(1)];
            }
            Op::blendFuncSeparate => {
                let v = [u(0), u(1), u(2), u(3)];
                for (k, e) in v.iter().enumerate() {
                    if !matches!(e, 0 | 1 | 0x0300..=0x0307 | 0x8001..=0x8004) && !(*e == 0x0308 && (k % 2 == 0 || self.v2)) {
                        return Err(BAD_ENUM);
                    }
                }
                let color = |e: u32| matches!(e, 0x8001 | 0x8002);
                let alpha = |e: u32| matches!(e, 0x8003 | 0x8004);
                if (color(v[0]) && alpha(v[1])) || (alpha(v[0]) && color(v[1])) {
                    return Err(BAD_OPERATION);
                }
                self.state.factors = v;
            }
            Op::blitFramebuffer => return self.blit([i(0), i(1), i(2), i(3)], [i(4), i(5), i(6), i(7)], u(8), u(9)),
            // (target, size or bytes, usage)
            Op::bufferData => {
                let id = self.bound_buffer(u(0))?;
                if !matches!(u(2), 0x88E0 | 0x88E4 | 0x88E8) && !(self.v2 && matches!(u(2), 0x88E1 | 0x88E2 | 0x88E5 | 0x88E6 | 0x88E9 | 0x88EA)) {
                    return Err(BAD_ENUM);
                }
                let len = match a.get(1) {
                    Some(V::Bytes(b)) => b.len(),
                    Some(V::Null) => return Err(BAD_VALUE),
                    _ => far(1)? as usize,
                };
                let b = self.buffers.get_mut(&id).ok_or(BAD_OPERATION)?;
                let memory = self.memory - b.data.len().min(self.memory) + len;
                if memory > MEMORY {
                    return Err(NO_MEMORY);
                }
                self.memory = memory;
                b.data = match data(a, 1) {
                    Some(d) => d.to_vec(),
                    None => vec![0; len],
                };
                b.usage = u(2);
            }
            Op::bufferSubData => {
                let id = self.bound_buffer(u(0))?;
                let (at, d) = (far(1)? as usize, data(a, 2).ok_or(BAD_VALUE)?);
                let b = self.buffers.get_mut(&id).ok_or(BAD_OPERATION)?;
                b.data.get_mut(at..at + d.len()).ok_or(BAD_VALUE)?.copy_from_slice(d);
            }
            // (from, to, read at, write at, size)
            Op::copyBufferSubData => {
                let (x, y) = (self.bound_buffer(u(0))?, self.bound_buffer(u(1))?);
                let (r, w, len) = (far(2)? as usize, far(3)? as usize, far(4)? as usize);
                let role = |id: u32| self.buffers.get(&id).map_or(0, |b| b.role);
                if role(x) != role(y) {
                    return Err(BAD_OPERATION);
                }
                let part = self.buffers.get(&x).ok_or(BAD_OPERATION)?.data.get(r..r + len).ok_or(BAD_VALUE)?.to_vec();
                if x == y && r < w + len && w < r + len {
                    return Err(BAD_VALUE);
                }
                self.buffers.get_mut(&y).ok_or(BAD_OPERATION)?.data.get_mut(w..w + len).ok_or(BAD_VALUE)?.copy_from_slice(&part);
            }
            Op::getBufferSubData => {
                let id = self.bound_buffer(u(0))?;
                let (at, len) = (far(1)? as usize, far(2)? as usize);
                return Ok(V::Bytes(self.buffers.get(&id).ok_or(BAD_OPERATION)?.data.get(at..at + len).ok_or(BAD_VALUE)?.to_vec()));
            }
            Op::getBufferParameter => {
                let id = self.bound_buffer(u(0))?;
                let b = self.buffers.get(&id).ok_or(BAD_OPERATION)?;
                return match u(1) {
                    0x8764 => Ok(n(b.data.len() as f64)),
                    0x8765 => Ok(n(if b.usage == 0 { 0x88E4 } else { b.usage })),
                    _ => Err(BAD_ENUM),
                };
            }
            Op::checkFramebufferStatus => {
                let id = match u(0) {
                    0x8D40 => self.draw_to,
                    0x8CA9 if self.v2 => self.draw_to,
                    0x8CA8 if self.v2 => self.read_from,
                    _ => return Err(BAD_ENUM),
                };
                return Ok(n(self.status(id)));
            }
            Op::clear => {
                if u(0) & !0x4500 != 0 {
                    return Err(BAD_VALUE);
                }
                self.clear(u(0), None)?;
            }
            // (what, which, four numbers as bits, kind: 0 float, 1 int, 2 uint, 3 depth and stencil)
            Op::clearBuffer => return self.clear_buffer(u(0), i(1), [u(2), u(3), u(4), u(5)], u(6)).map(|_| V::Undefined),
            Op::clearColor => self.clear_color = [f(0), f(1), f(2), f(3)],
            Op::clearDepth => self.clear_depth = f(0).max(0.0).min(1.0),
            Op::clearStencil => self.clear_stencil = i(0),
            Op::colorMask => self.state.color_mask = [b(0), b(1), b(2), b(3)],
            Op::cullFace => {
                if !matches!(u(0), 0x0404 | 0x0405 | 0x0408) {
                    return Err(BAD_ENUM);
                }
                self.cull = u(0);
            }
            Op::depthFunc => {
                if !(0x0200..=0x0207).contains(&u(0)) {
                    return Err(BAD_ENUM);
                }
                self.state.depth_func = u(0);
            }
            Op::depthMask => self.state.depth_write = b(0),
            Op::depthRange => {
                if f(0) > f(1) {
                    return Err(BAD_OPERATION);
                }
                self.state.range = [f(0).max(0.0).min(1.0), f(1).max(0.0).min(1.0)];
            }
            Op::enable | Op::disable => {
                if !matches!(u(0), 0x0BE2 | 0x0B44 | 0x0B71 | 0x0BD0 | 0x8037 | 0x809E | 0x80A0 | 0x0C11 | 0x0B90) && !(self.v2 && u(0) == 0x8C89) {
                    return Err(BAD_ENUM);
                }
                if op == Op::enable {
                    self.caps.insert(u(0));
                } else {
                    self.caps.remove(&u(0));
                }
            }
            Op::enableAttrib => {
                let k = u(0) as usize;
                let v = self.arrays.get_mut(&self.array).ok_or(BAD_OPERATION)?;
                v.at.get_mut(k).ok_or(BAD_VALUE)?.on = b(1);
            }
            Op::extension => {
                let Some(e) = self.extensions().iter().find(|e| e.eq_ignore_ascii_case(text(a, 0))) else { return Ok(V::Null) };
                self.extensions.insert(e);
                // (Two that bring another one with them.)
                match *e {
                    "OES_texture_float" => {
                        self.extensions.insert("WEBGL_color_buffer_float");
                        self.extensions.insert("EXT_float_blend");
                    }
                    "OES_texture_half_float" => {
                        self.extensions.insert("EXT_color_buffer_half_float");
                    }
                    _ => {}
                }
                return Ok(V::String(e.to_string()));
            }
            Op::frontFace => {
                if !matches!(u(0), 0x0900 | 0x0901) {
                    return Err(BAD_ENUM);
                }
                self.state.clockwise = u(0) == 0x0900;
            }
            Op::hint => {
                if !matches!(u(0), 0x8192 | 0x8B8B) || !(0x1100..=0x1102).contains(&u(1)) {
                    return Err(BAD_ENUM);
                }
                self.hints.insert(u(0), u(1));
            }
            Op::invalidate => {
                if !matches!(u(0), 0x8D40 | 0x8CA8 | 0x8CA9) {
                    return Err(BAD_ENUM);
                }
            }
            Op::lineWidth => {
                if !(f(0) > 0.0) {
                    return Err(BAD_VALUE);
                }
                self.state.line_width = f(0);
            }
            Op::polygonOffset => self.offset = [f(0), f(1)],
            Op::sampleCoverage => self.coverage = (f(0).max(0.0).min(1.0), b(1)),
            Op::scissor | Op::viewport => {
                if i(2) < 0 || i(3) < 0 {
                    return Err(BAD_VALUE);
                }
                let r = [i(0), i(1), i(2), i(3)];
                if op == Op::scissor { self.scissor = r } else { self.state.viewport = [r[0], r[1], r[2].min(TEXTURE_MAX), r[3].min(TEXTURE_MAX)] }
            }
            Op::stencilFuncSeparate => {
                if !(0x0200..=0x0207).contains(&u(1)) {
                    return Err(BAD_ENUM);
                }
                for k in sides(u(0))? {
                    let s = &mut self.state.stencil[k];
                    (s.func, s.reference, s.mask) = (u(1), i(2), u(3));
                }
            }
            Op::stencilMaskSeparate => {
                for k in sides(u(0))? {
                    self.state.stencil[k].write = u(1);
                }
            }
            Op::stencilOpSeparate => {
                if [u(1), u(2), u(3)].iter().any(|o| !matches!(o, 0 | 0x1E00..=0x1E03 | 0x150A | 0x8507 | 0x8508)) {
                    return Err(BAD_ENUM);
                }
                for k in sides(u(0))? {
                    self.state.stencil[k].ops = [u(1), u(2), u(3)];
                }
            }
            Op::create => {
                let id = self.next;
                self.next += 1;
                match u(0) {
                    BUFFER => drop(self.buffers.insert(id, Buffer::default())),
                    FRAMEBUFFER => drop(self.framebuffers.insert(id, Framebuffer { at: [Attached::default(); 18], draw: vec![0x8CE0], read: 0x8CE0, bound: false })),
                    PROGRAM => drop(self.programs.insert(id, Program::default())),
                    RENDERBUFFER => drop(self.renderbuffers.insert(id, Renderbuffer { image: Image::empty(), internal: 0x8056, samples: 0, bound: false, deleted: false })),
                    SHADER => {
                        if !matches!(u(1), 0x8B30 | 0x8B31) {
                            return Err(BAD_ENUM);
                        }
                        self.shaders.insert(id, Shader { fragment: u(1) == 0x8B30, source: String::new(), compiled: None, tried: false, log: String::new(), deleted: false });
                    }
                    TEXTURE => drop(self.textures.insert(id, Texture { target: 0, faces: Vec::new(), look: Look::new(), base: 0, last: 1000, fixed: None, deleted: false })),
                    QUERY => drop(self.queries.insert(id, Query::default())),
                    SAMPLER => drop(self.samplers.insert(id, Sampler { look: Look::new() })),
                    FEEDBACK => drop(self.feedbacks.insert(id, Feedback::default())),
                    _ => drop(self.arrays.insert(id, Vertices::default())),
                }
                return Ok(n(id));
            }
            Op::delete => return self.delete(u(0), u(1)),
            Op::is => {
                let id = u(1);
                return Ok(V::Bool(match u(0) {
                    BUFFER => self.buffers.get(&id).is_some_and(|b| b.role != 0 && !b.deleted),
                    FRAMEBUFFER => self.framebuffers.get(&id).is_some_and(|f| f.bound),
                    PROGRAM => self.programs.contains_key(&id),
                    RENDERBUFFER => self.renderbuffers.get(&id).is_some_and(|r| r.bound && !r.deleted),
                    SHADER => self.shaders.contains_key(&id),
                    TEXTURE => self.textures.get(&id).is_some_and(|t| t.target != 0 && !t.deleted),
                    QUERY => self.queries.get(&id).is_some_and(|q| q.target != 0),
                    SAMPLER => self.samplers.contains_key(&id),
                    SYNC => self.syncs.contains(&id),
                    FEEDBACK => id != 0 && self.feedbacks.get(&id).is_some_and(|f| f.bound),
                    _ => id != 0 && self.arrays.get(&id).is_some_and(|v| v.bound),
                }));
            }
            Op::shaderSource => {
                let s = self.shaders.get_mut(&u(0)).ok_or(BAD_VALUE)?;
                s.source = text(a, 1).to_string();
            }
            Op::getShaderSource => return Ok(V::String(self.shaders.get(&u(0)).ok_or(BAD_VALUE)?.source.clone())),
            Op::compileShader => self.compile(u(0))?,
            Op::getShaderInfoLog => return Ok(V::String(self.shaders.get(&u(0)).ok_or(BAD_VALUE)?.log.clone())),
            Op::getShaderParameter => {
                let s = self.shaders.get(&u(0)).ok_or(BAD_VALUE)?;
                return Ok(match u(1) {
                    0x8B4F => n(if s.fragment { 0x8B30 } else { 0x8B31 }),
                    0x8B80 => V::Bool(s.deleted),
                    0x8B81 => V::Bool(s.compiled.is_some()),
                    _ => return Err(BAD_ENUM),
                });
            }
            Op::linkProgram | Op::useProgram | Op::validateProgram | Op::getProgramInfoLog | Op::getProgramParameter | Op::getAttachedShaders | Op::getActiveAttrib | Op::getActiveUniform | Op::getActiveUniformBlockName | Op::getActiveUniformBlockParameter
            | Op::getActiveUniforms | Op::getAttribLocation | Op::getFragDataLocation | Op::getTransformFeedbackVarying | Op::getUniform | Op::getUniformBlockIndex | Op::getUniformIndices | Op::getUniformLocation | Op::transformFeedbackVaryings | Op::uniform
            | Op::uniformBlockBinding => return self.program_call(op, a),
            Op::vertexAttrib => {
                // (index, kind, four numbers as bits)
                let g = self.generic.get_mut(u(0) as usize).ok_or(BAD_VALUE)?;
                *g = ([u(2), u(3), u(4), u(5)], [glsl::Base::F, glsl::Base::I, glsl::Base::U][(u(1) as usize).min(2)]);
            }
            Op::vertexAttribDivisor => self.arrays.get_mut(&self.array).ok_or(BAD_OPERATION)?.at.get_mut(u(0) as usize).ok_or(BAD_VALUE)?.divisor = u(1),
            // (index, size, type, normalized, stride, offset, whole)
            Op::vertexAttribPointer => {
                let part = attrib_size(u(2)).filter(|_| if b(6) { u(2) != texture::FLOAT && u(2) != texture::HALF && !packed(u(2)) } else { self.v2 || !matches!(u(2), texture::INT | texture::UINT | texture::HALF | 0x8368 | 0x8D9F) });
                let part = part.ok_or(BAD_ENUM)?;
                if u(0) as usize >= ATTRIBS || !(1..=4).contains(&i(1)) || !(0..=255).contains(&i(4)) || num(a, 5) < 0.0 {
                    return Err(BAD_VALUE);
                }
                if packed(u(2)) && i(1) != 4 {
                    return Err(BAD_OPERATION);
                }
                let buffer = self.bound.get(&0x8892).copied().unwrap_or(0);
                if u(4) % part != 0 || u(5) % part != 0 || (buffer == 0 && num(a, 5) != 0.0) {
                    return Err(BAD_OPERATION);
                }
                let t = &mut self.arrays.get_mut(&self.array).ok_or(BAD_OPERATION)?.at[u(0) as usize];
                *t = Attrib { on: t.on, divisor: t.divisor, size: u(1), kind: u(2), normalized: b(3), stride: u(4), offset: u(5), whole: b(6), buffer };
            }
            Op::getVertexAttrib => {
                let k = u(0) as usize;
                let v = self.arrays.get(&self.array).ok_or(BAD_OPERATION)?.at.get(k).ok_or(BAD_VALUE)?;
                let more = self.v2 || self.has("ANGLE_instanced_arrays");
                return Ok(match u(1) {
                    0x889F => if v.buffer == 0 { V::Null } else { n(v.buffer) },
                    0x8622 => V::Bool(v.on),
                    0x8623 => n(v.size),
                    0x8624 => n(v.stride),
                    0x8625 => n(v.kind),
                    0x886A => V::Bool(v.normalized),
                    0x88FD if self.v2 => V::Bool(v.whole),
                    0x88FE if more => n(v.divisor),
                    0x8645 => n(v.offset),
                    0x8626 => {
                        let (g, base) = self.generic[k];
                        let kind = base as u32;
                        V::List([n(kind)].into_iter().chain(g.iter().map(|x| match base {
                            glsl::Base::F => n(f32::from_bits(*x)),
                            glsl::Base::I => n(*x as i32),
                            _ => n(*x),
                        })).collect())
                    }
                    _ => return Err(BAD_ENUM),
                });
            }
            Op::pixelStorei => self.pixel_store(u(0), i(1))?,
            Op::framebufferRenderbuffer => {
                let id = self.framebuffer_target(u(0))?;
                let at = self.attachment(u(1))?;
                if u(2) != 0x8D41 {
                    return Err(BAD_ENUM);
                }
                if u(3) != 0 && !self.renderbuffers.get(&u(3)).is_some_and(|r| r.bound && !r.deleted) {
                    return Err(BAD_OPERATION);
                }
                let v = if u(3) == 0 { Attached::default() } else { Attached { kind: 1, id: u(3), ..Attached::default() } };
                self.attach(id, at, v)?;
            }
            // (target, attachment, texture target or 0, texture, level, layer)
            Op::framebufferTexture => {
                let id = self.framebuffer_target(u(0))?;
                let at = self.attachment(u(1))?;
                let layers = u(2) == 0;
                if u(3) == 0 {
                    self.attach(id, at, Attached::default())?;
                    return Ok(V::Undefined);
                }
                let t = self.textures.get(&u(3)).filter(|t| !t.deleted).ok_or(BAD_OPERATION)?;
                let face = match u(2) {
                    0x0DE1 | 0 => 0,
                    x @ 0x8515..=0x851A => x - 0x8515,
                    _ => return Err(BAD_ENUM),
                };
                let fits = match u(2) {
                    0 => matches!(t.target, 0x806F | 0x8C1A),
                    0x0DE1 => t.target == 0x0DE1,
                    _ => t.target == 0x8513,
                };
                if !fits {
                    return Err(BAD_OPERATION);
                }
                let most = if t.target == 0x806F { VOLUME_MAX } else { TEXTURE_MAX };
                if i(4) < 0 || i(4) > most.ilog2() as i32 || (i(4) > 0 && !self.v2 && !self.has("OES_fbo_render_mipmap")) || i(5) < 0 || (layers && i(5) >= VOLUME_MAX) {
                    return Err(BAD_VALUE);
                }
                self.attach(id, at, Attached { kind: 2, id: u(3), level: u(4), face, layer: u(5) })?;
            }
            Op::getFramebufferAttachmentParameter => return self.attachment_parameter(u(0), u(1), u(2)),
            Op::drawBuffers => {
                let l: Vec<u32> = (0..a.len()).map(u).collect();
                if l.len() > BUFFERS {
                    return Err(BAD_VALUE);
                }
                if self.draw_to == 0 {
                    if l.len() != 1 || !matches!(l[0], 0 | 0x0405) {
                        return Err(if l.iter().all(|x| matches!(x, 0 | 0x0405) || (0x8CE0..0x8CF0).contains(x)) { BAD_OPERATION } else { BAD_ENUM });
                    }
                    self.back_draw = l[0];
                } else {
                    for (k, x) in l.iter().enumerate() {
                        if *x != 0 && *x != 0x8CE0 + k as u32 {
                            return Err(if (0x8CE0..0x8D00).contains(x) || *x == 0x0405 { BAD_OPERATION } else { BAD_ENUM });
                        }
                    }
                    self.framebuffers.get_mut(&self.draw_to).ok_or(BAD_OPERATION)?.draw = l;
                }
            }
            Op::readBuffer => {
                let x = u(0);
                if !matches!(x, 0 | 0x0405) && !(0x8CE0..0x8D00).contains(&x) {
                    return Err(BAD_ENUM);
                }
                if self.read_from == 0 {
                    if x >= 0x8CE0 {
                        return Err(BAD_OPERATION);
                    }
                    self.back_read = x;
                } else {
                    if x == 0x0405 || x >= 0x8CE0 + BUFFERS as u32 {
                        return Err(BAD_OPERATION);
                    }
                    self.framebuffers.get_mut(&self.read_from).ok_or(BAD_OPERATION)?.read = x;
                }
            }
            // (target, samples, format, width, height)
            Op::renderbufferStorage => {
                if u(0) != 0x8D41 {
                    return Err(BAD_ENUM);
                }
                let gl = match u(2) {
                    0x84F9 if !self.v2 => 0x88F0,
                    0x84F9 => 0x88F0,
                    x => x,
                };
                let f = texture::sized(gl).filter(|f| f.draw == 1 || (f.draw == 2 && self.draws_floats(f))).ok_or(BAD_ENUM)?;
                if !self.v2 && !matches!(gl, 0x8056 | 0x8057 | 0x8D62 | 0x81A5 | 0x8D48 | 0x88F0 | 0x8C43 | 0x881A | 0x8814) {
                    return Err(BAD_ENUM);
                }
                if i(1) < 0 || i(3) < 0 || i(4) < 0 || i(3) > TEXTURE_MAX || i(4) > TEXTURE_MAX {
                    return Err(BAD_VALUE);
                }
                if i(1) > 4 || (i(1) > 0 && matches!(f.kind, Kind::Int | Kind::Uint)) {
                    return Err(BAD_OPERATION);
                }
                let room = self.room(f, u(3), u(4), 1)?;
                let r = self.renderbuffers.get_mut(&self.renderbuffer).ok_or(BAD_OPERATION)?;
                self.memory = self.memory.saturating_sub(r.image.bytes()) + room;
                r.image = Image::new(f, u(3), u(4), 1);
                if let Store::Depth(v) = &mut r.image.store {
                    v.fill(1.0);
                }
                (r.internal, r.samples) = (u(2), u(1));
            }
            Op::getRenderbufferParameter => {
                if u(0) != 0x8D41 {
                    return Err(BAD_ENUM);
                }
                let r = self.renderbuffers.get(&self.renderbuffer).ok_or(BAD_OPERATION)?;
                let (c, d, s) = format_bits(r.image.format, r.image.w > 0);
                return Ok(n(match u(1) {
                    0x8D42 => r.image.w,
                    0x8D43 => r.image.h,
                    0x8D44 => r.internal,
                    0x8D50..=0x8D53 => c[u(1) as usize - 0x8D50],
                    0x8D54 => d,
                    0x8D55 => s,
                    0x8CAB if self.v2 => r.samples,
                    _ => return Err(BAD_ENUM),
                }));
            }
            Op::tex => return self.tex_call(a),
            Op::compressedTex => return self.compressed_call(a),
            Op::texStorage => return self.storage(u(0), u(1), i(2), u(3), [i(4), i(5), i(6)]),
            Op::copyTexImage2D => return self.copy_image(u(0), i(1), u(2), [i(3), i(4), i(5), i(6)], i(7)),
            // (target, level, x, y, z, from x, from y, width, height, three?)
            Op::copyTexSub => return self.copy_sub(u(0), i(1), [i(2), i(3), i(4)], [i(5), i(6), i(7), i(8)], b(9)),
            Op::generateMipmap => return self.mipmap(u(0)),
            Op::texParameter | Op::samplerParameter => {
                // (target or sampler, name, value as a float, value as a whole number)
                let v2 = self.v2;
                if u(1) == 0x84FE {
                    if !self.has("EXT_texture_filter_anisotropic") {
                        return Err(BAD_ENUM);
                    }
                    if !(f(2) >= 1.0) {
                        return Err(BAD_VALUE);
                    }
                }
                if op == Op::samplerParameter {
                    let s = self.samplers.get_mut(&u(0)).ok_or(BAD_OPERATION)?;
                    return set_look(&mut s.look, u(1), f(2), i(3), v2).map(|_| V::Undefined);
                }
                let id = self.bound_texture(u(0))?;
                let t = self.textures.get_mut(&id).ok_or(BAD_OPERATION)?;
                match u(1) {
                    0x813C | 0x813D if v2 => {
                        if i(3) < 0 {
                            return Err(BAD_VALUE);
                        }
                        if u(1) == 0x813C { t.base = i(3) as u32 } else { t.last = i(3) as u32 }
                    }
                    _ => set_look(&mut t.look, u(1), f(2), i(3), v2)?,
                }
            }
            Op::getTexParameter | Op::getSamplerParameter => {
                if u(1) == 0x84FE && !self.has("EXT_texture_filter_anisotropic") {
                    return Err(BAD_ENUM);
                }
                if op == Op::getSamplerParameter {
                    let s = self.samplers.get(&u(0)).ok_or(BAD_OPERATION)?;
                    return get_look(&s.look, u(1), true).ok_or(BAD_ENUM);
                }
                let id = self.bound_texture(u(0))?;
                let t = self.textures.get(&id).ok_or(BAD_OPERATION)?;
                return match u(1) {
                    0x813C if self.v2 => Ok(n(t.base)),
                    0x813D if self.v2 => Ok(n(t.last)),
                    0x912F if self.v2 => Ok(V::Bool(t.fixed.is_some())),
                    0x82DF if self.v2 => Ok(n(t.fixed.unwrap_or(0))),
                    x => get_look(&t.look, x, self.v2).ok_or(BAD_ENUM),
                };
            }
            // (mode, first or offset, count, type or 0, instances); false = it took too long

            Op::draw => {
                return Ok(V::Bool(self.draw(u(0), num(a, 1), num(a, 2), u(3), num(a, 4))?));
            }
            Op::drawingSize => return Ok(list([self.back.w, self.back.h])),
            Op::readPixels => return self.read_pixels(a),
            Op::getError => return Ok(n(self.errors.pop_first().unwrap_or(0))),
            Op::getParameter => return self.parameter(u(0)),
            Op::getIndexedParameter => {
                let k = u(1) as usize;
                let v = match u(0) {
                    0x8A28..=0x8A2A => *self.blocks.get(k).ok_or(BAD_VALUE)?,
                    0x8C8F | 0x8C84 | 0x8C85 => *self.feedbacks.get(&self.feedback).ok_or(BAD_OPERATION)?.buffers.get(k).ok_or(BAD_VALUE)?,
                    _ => return Err(BAD_ENUM),
                };
                return Ok(match u(0) {
                    0x8A28 | 0x8C8F => if v.0 == 0 { V::Null } else { n(v.0) },
                    0x8A29 | 0x8C84 => n(v.1),
                    _ => n(if v.2 == u32::MAX { 0 } else { v.2 }),
                });
            }
            Op::getInternalformatParameter => {
                if u(0) != 0x8D41 || u(2) != 0x80A9 {
                    return Err(BAD_ENUM);
                }
                let f = texture::sized(u(1)).filter(|f| f.draw == 1 || (f.draw == 2 && self.draws_floats(f))).or(if matches!(u(1), texture::RGB | texture::RGBA) { texture::sized(texture::RGBA8) } else { None }).ok_or(BAD_ENUM)?;
                return Ok(list(if matches!(f.kind, Kind::Int | Kind::Uint) { vec![] } else { vec![4] }));
            }
            Op::fenceSync => {
                if u(0) != 0x9117 {
                    return Err(BAD_ENUM);
                }
                if u(1) != 0 {
                    return Err(BAD_VALUE);
                }
                let id = self.next;
                self.next += 1;
                self.syncs.insert(id);
                return Ok(n(id));
            }
            Op::clientWaitSync | Op::waitSync | Op::getSyncParameter => {
                if !self.syncs.contains(&u(0)) {
                    return Err(BAD_VALUE);
                }
                return Ok(match op {
                    Op::clientWaitSync if u(1) & !1 != 0 => return Err(BAD_VALUE),
                    Op::clientWaitSync => n(0x911Au32),
                    Op::waitSync if u(1) != 0 || num(a, 2) != -1.0 => return Err(BAD_VALUE),
                    Op::waitSync => V::Undefined,
                    _ => n(match u(1) {
                        0x9112 => 0x9116u32,
                        0x9113 => 0x9117,
                        0x9114 => 0x9119,
                        0x9115 => 0,
                        _ => return Err(BAD_ENUM),
                    }),
                });
            }
            Op::say => return Err(u(0)),
            Op::lose => {
                self.lost = true;
                self.errors.insert(LOST);
            }
            Op::restore => return Err(BAD_OPERATION),
        }
        Ok(V::Undefined)
    }

    // ---- objects

    fn buffer_target(&self, t: u32) -> Result<(), u32> {
        if matches!(t, 0x8892 | 0x8893) || (self.v2 && matches!(t, 0x8F36 | 0x8F37 | 0x88EB | 0x88EC | 0x8A11 | 0x8C8E)) { Ok(()) } else { Err(BAD_ENUM) }
    }
    /// A buffer for elements is never used for anything else.
    fn role(&mut self, target: u32, id: u32) -> Result<(), u32> {
        if id == 0 {
            return Ok(());
        }
        let b = self.buffers.get_mut(&id).filter(|b| !b.deleted).ok_or(BAD_OPERATION)?;
        let role = match target {
            0x8893 => 1,
            0x8F36 | 0x8F37 if b.role != 0 => b.role,
            _ => 2,
        };
        if b.role != 0 && b.role != role {
            return Err(BAD_OPERATION);
        }
        b.role = role;
        Ok(())
    }
    fn bound_buffer(&self, target: u32) -> Result<u32, u32> {
        self.buffer_target(target)?;
        let id = if target == 0x8893 { self.arrays.get(&self.array).map_or(0, |v| v.elements) } else { self.bound.get(&target).copied().unwrap_or(0) };
        if id == 0 { Err(BAD_OPERATION) } else { Ok(id) }
    }
    fn texture_place(&self, target: u32) -> Result<usize, u32> {
        Ok(match target {
            0x0DE1 => 0,
            0x8513 => 1,
            0x806F if self.v2 => 2,
            0x8C1A if self.v2 => 3,
            _ => return Err(BAD_ENUM),
        })
    }
    fn bound_texture(&self, target: u32) -> Result<u32, u32> {
        let k = self.texture_place(target)?;
        match self.units[self.unit][k] {
            0 => Err(BAD_OPERATION),
            t => Ok(t),
        }
    }
    fn framebuffer_target(&self, t: u32) -> Result<u32, u32> {
        let id = match t {
            0x8D40 => self.draw_to,
            0x8CA9 if self.v2 => self.draw_to,
            0x8CA8 if self.v2 => self.read_from,
            _ => return Err(BAD_ENUM),
        };
        if id == 0 { Err(BAD_OPERATION) } else { Ok(id) }
    }
    /// The places of an attachment; two for DEPTH_STENCIL.
    fn attachment(&self, a: u32) -> Result<[usize; 2], u32> {
        Ok(match a {
            0x8CE0 => [0; 2],
            0x8CE1..=0x8CE7 if self.v2 || self.has("WEBGL_draw_buffers") => [(a - 0x8CE0) as usize; 2],
            0x8D00 => [DEPTH_AT; 2],
            0x8D20 => [STENCIL_AT; 2],
            0x821A => [DEPTH_AT, STENCIL_AT],
            _ => return Err(BAD_ENUM),
        })
    }
    fn attach(&mut self, id: u32, at: [usize; 2], v: Attached) -> Result<(), u32> {
        let f = self.framebuffers.get_mut(&id).ok_or(BAD_OPERATION)?;
        let old = [f.at[at[0]], f.at[at[1]]];
        f.at[at[0]] = v;
        f.at[at[1]] = v;
        for o in old {
            self.forget_picture(o);
        }
        Ok(())
    }
    /// A deleted picture stays only as long as a framebuffer has it.
    fn forget_picture(&mut self, a: Attached) {
        let used = |g: &Self| g.framebuffers.values().any(|f| f.at.iter().any(|x| x.kind == a.kind && x.id == a.id));
        if a.kind == 1 && self.renderbuffers.get(&a.id).is_some_and(|r| r.deleted) && !used(self) {
            if let Some(r) = self.renderbuffers.remove(&a.id) {
                self.memory = self.memory.saturating_sub(r.image.bytes());
            }
        } else if a.kind == 2 && self.textures.get(&a.id).is_some_and(|t| t.deleted) && !used(self) {
            if let Some(t) = self.textures.remove(&a.id) {
                let bytes: usize = t.faces.iter().flatten().map(Image::bytes).sum();
                self.memory = self.memory.saturating_sub(bytes);
            }
        }
    }
    fn forget_shader(&mut self, id: u32) {
        if self.shaders.get(&id).is_some_and(|s| s.deleted) && !self.programs.values().any(|p| p.shaders.contains(&id)) {
            self.shaders.remove(&id);
        }
    }
    fn forget_program(&mut self, id: u32) {
        if self.programs.get(&id).is_some_and(|p| p.deleted) && self.program != id && let Some(p) = self.programs.remove(&id) {
            for s in p.shaders {
                self.forget_shader(s);
            }
        }
    }
    fn delete(&mut self, kind: u32, id: u32) -> Result<V, u32> {
        if id == 0 {
            return Ok(V::Undefined);
        }
        match kind {
            BUFFER => {
                self.bound.values_mut().filter(|v| **v == id).for_each(|v| *v = 0);
                self.blocks.iter_mut().filter(|b| b.0 == id).for_each(|b| *b = (0, 0, 0));
                if let Some(f) = self.feedbacks.get_mut(&self.feedback) {
                    f.buffers.iter_mut().filter(|b| b.0 == id).for_each(|b| *b = (0, 0, 0));
                }
                if let Some(v) = self.arrays.get_mut(&self.array) {
                    if v.elements == id {
                        v.elements = 0;
                    }
                    v.at.iter_mut().filter(|x| x.buffer == id).for_each(|x| x.buffer = 0);
                }
                let used = self.arrays.values().any(|v| v.elements == id || v.at.iter().any(|x| x.buffer == id));
                if used {
                    if let Some(b) = self.buffers.get_mut(&id) {
                        b.deleted = true;
                    }
                } else if let Some(b) = self.buffers.remove(&id) {
                    self.memory = self.memory.saturating_sub(b.data.len());
                }
            }
            FRAMEBUFFER => {
                if self.draw_to == id {
                    self.draw_to = 0;
                }
                if self.read_from == id {
                    self.read_from = 0;
                }
                if let Some(f) = self.framebuffers.remove(&id) {
                    f.at.iter().for_each(|a| self.forget_picture(*a));
                }
            }
            PROGRAM => {
                if let Some(p) = self.programs.get_mut(&id) {
                    p.deleted = true;
                }
                self.forget_program(id);
            }
            SHADER => {
                if let Some(s) = self.shaders.get_mut(&id) {
                    s.deleted = true;
                }
                self.forget_shader(id);
            }
            RENDERBUFFER | TEXTURE => {
                let kind = if kind == TEXTURE { 2 } else { 1 };
                if kind == 1 {
                    if self.renderbuffer == id {
                        self.renderbuffer = 0;
                    }
                    self.renderbuffers.get_mut(&id).ok_or(BAD_OPERATION)?.deleted = true;
                } else {
                    self.units.iter_mut().flatten().filter(|t| **t == id).for_each(|t| *t = 0);
                    self.textures.get_mut(&id).ok_or(BAD_OPERATION)?.deleted = true;
                }
                for f in [self.draw_to, self.read_from] {
                    if let Some(f) = self.framebuffers.get_mut(&f) {
                        f.at.iter_mut().filter(|a| a.kind == kind && a.id == id).for_each(|a| *a = Attached::default());
                    }
                }
                self.forget_picture(Attached { kind, id, ..Attached::default() });
            }
            QUERY => {
                self.running.iter_mut().filter(|q| **q == id).for_each(|q| *q = 0);
                self.queries.remove(&id);
            }
            SAMPLER => {
                self.unit_samplers.iter_mut().filter(|s| **s == id).for_each(|s| *s = 0);
                self.samplers.remove(&id);
            }
            SYNC => {
                self.syncs.remove(&id);
            }
            FEEDBACK => {
                if self.feedbacks.get(&id).is_some_and(|f| f.active) {
                    return Err(BAD_OPERATION);
                }
                if self.feedback == id {
                    self.feedback = 0;
                }
                self.feedbacks.remove(&id);
            }
            _ => {
                if self.array == id {
                    self.array = 0;
                }
                self.arrays.remove(&id);
            }
        }
        Ok(V::Undefined)
    }

    fn compile(&mut self, id: u32) -> Result<(), u32> {
        let extensions: Vec<&str> = [
            ("EXT_frag_depth", "GL_EXT_frag_depth"),
            ("EXT_shader_texture_lod", "GL_EXT_shader_texture_lod"),
            ("OES_standard_derivatives", "GL_OES_standard_derivatives"),
            ("WEBGL_draw_buffers", "GL_EXT_draw_buffers"),
        ]
        .iter()
        .filter(|e| !self.v2 && self.extensions.contains(e.0))
        .map(|e| e.1)
        .collect();
        let v2 = self.v2;
        let s = self.shaders.get_mut(&id).ok_or(BAD_VALUE)?;
        self.work += 64 * s.source.len() as u64;
        s.tried = true;
        match glsl::compile(&s.source, glsl::Setting { fragment: s.fragment, webgl2: v2, extensions: &extensions, draw_buffers: BUFFERS as u32 }) {
            Ok(c) => {
                s.compiled = Some(alloc::rc::Rc::new(c));
                s.log = String::new();
            }
            Err(e) => {
                s.compiled = None;
                s.log = e;
            }
        }
        Ok(())
    }

    // ---- state

    fn pixel_store(&mut self, name: u32, v: i32) -> Result<(), u32> {
        let size = |v: i32| if v < 0 { Err(BAD_VALUE) } else { Ok(v as u32) };
        match name {
            0x9240 => self.flip = v != 0,
            0x9241 => self.premultiply = v != 0,
            0x9243 => {
                if !matches!(v, 0 | 0x9244) {
                    return Err(BAD_VALUE);
                }
                self.convert = v as u32;
            }
            0x0CF5 | 0x0D05 => {
                if !matches!(v, 1 | 2 | 4 | 8) {
                    return Err(BAD_VALUE);
                }
                if name == 0x0CF5 { self.unpack.alignment = v as u32 } else { self.pack.alignment = v as u32 }
            }
            _ if !self.v2 => return Err(BAD_ENUM),
            0x0CF2 => self.unpack.row = size(v)?,
            0x0CF3 => self.unpack.skip_rows = size(v)?,
            0x0CF4 => self.unpack.skip_pixels = size(v)?,
            0x806D => self.unpack.skip_images = size(v)?,
            0x806E => self.unpack.height = size(v)?,
            0x0D02 => self.pack.row = size(v)?,
            0x0D03 => self.pack.skip_rows = size(v)?,
            0x0D04 => self.pack.skip_pixels = size(v)?,
            _ => return Err(BAD_ENUM),
        }
        Ok(())
    }

    fn parameter(&mut self, p: u32) -> Result<V, u32> {
        let id = |x: u32| Ok(if x == 0 { V::Null } else { n(x) });
        let s = &self.state;
        let v2 = self.v2;
        let at = |k: u32| self.bound.get(&k).copied().unwrap_or(0);
        let bits = |g: &Self| {
            let t = if g.draw_to == 0 { Some((g.back.format, g.back_depth.as_ref().map(|d| d.format))) } else { None };
            let (mut c, mut d, mut st) = ([0; 4], 0, 0);
            if let Some((f, z)) = t {
                c = f.bits.map(|b| b as u32);
                if let Some(z) = z {
                    (_, d, st) = format_bits(z, true);
                }
            } else if let Some(f) = g.framebuffers.get(&g.draw_to) {
                if let Some(i) = g.image_of(&f.at[0]) {
                    c = format_bits(i.format, true).0;
                }
                if let Some(i) = g.image_of(&f.at[DEPTH_AT]) {
                    d = format_bits(i.format, true).1;
                }
                if let Some(i) = g.image_of(&f.at[STENCIL_AT]) {
                    st = format_bits(i.format, true).2;
                }
            }
            (c, d, st)
        };
        Ok(match p {
            0x84E0 => n(0x84C0 + self.unit as u32),
            0x846E => list([1, 1]),
            0x846D => list([1.0, POINT_MAX]),
            0x0D52..=0x0D55 => n(bits(self).0[(p - 0x0D52) as usize]),
            0x0D56 => n(bits(self).1),
            0x0D57 => n(bits(self).2),
            0x0D50 => n(8),
            0x8894 => return id(at(0x8892)),
            0x8895 => return id(self.arrays.get(&self.array).map_or(0, |v| v.elements)),
            0x0BE2 | 0x0B44 | 0x0B71 | 0x0BD0 | 0x8037 | 0x809E | 0x80A0 | 0x0C11 | 0x0B90 => V::Bool(self.caps.contains(&p)),
            0x8005 => list(s.constant),
            0x80C9 => n(s.factors[0]),
            0x80C8 => n(s.factors[1]),
            0x80CB => n(s.factors[2]),
            0x80CA => n(s.factors[3]),
            0x8009 => n(s.equations[0]),
            0x883D => n(s.equations[1]),
            0x0C22 => list(self.clear_color),
            0x0C23 => V::List(s.color_mask.iter().map(|b| V::Bool(*b)).collect()),
            0x86A3 => {
                let mut l = Vec::new();
                if self.has("WEBGL_compressed_texture_s3tc") {
                    l.extend(0x83F0u32..=0x83F3);
                }
                if self.has("WEBGL_compressed_texture_s3tc_srgb") {
                    l.extend(0x8C4Cu32..=0x8C4F);
                }
                list(l)
            }
            0x0B45 => n(self.cull),
            0x8B8D => return id(self.program),
            0x0B73 => n(self.clear_depth),
            0x0B74 => n(s.depth_func),
            0x0B70 => list(s.range),
            0x0B72 => V::Bool(s.depth_write),
            0x8CA6 => return id(self.draw_to),
            0x0B46 => n(if s.clockwise { 0x0900 } else { 0x0901 }),
            0x8192 => n(self.hints.get(&p).copied().unwrap_or(0x1100)),
            0x8B8B if v2 || self.has("OES_standard_derivatives") => n(self.hints.get(&p).copied().unwrap_or(0x1100)),
            0x8B9B | 0x8B9A => {
                let f = self.read_image().map(|(i, _)| i.format).ok_or(BAD_OPERATION)?;
                n(if p == 0x8B9B { read_as(f).0 } else { read_as(f).1 })
            }
            0x0B21 => n(s.line_width),
            0x8B4D => n(UNITS as u32),
            0x851C | 0x0D33 => n(TEXTURE_MAX),
            0x84E8 => n(TEXTURE_MAX),
            0x8DFD | 0x8DFB => n(UNIFORMS),
            0x8872 | 0x8B4C => n(16),
            0x8DFC => n(VARYINGS),
            0x8869 => n(ATTRIBS as u32),
            0x0D3A => list([TEXTURE_MAX; 2]),
            0x0D05 => n(self.pack.alignment),
            0x0CF5 => n(self.unpack.alignment),
            0x8038 => n(self.offset[0]),
            0x2A00 => n(self.offset[1]),
            0x8CA7 => return id(self.renderbuffer),
            0x80A8 | 0x80A9 => n(0),
            0x80AA => n(self.coverage.0),
            0x80AB => V::Bool(self.coverage.1),
            0x0C10 => list(self.scissor),
            0x8B8C => V::String(if v2 { "WebGL GLSL ES 3.00 (Cyber)" } else { "WebGL GLSL ES 1.0 (Cyber)" }.into()),
            0x1F02 => V::String(if v2 { "WebGL 2.0 (Cyber)" } else { "WebGL 1.0 (Cyber)" }.into()),
            0x1F00 => V::String("Cyber Universe".into()),
            0x1F01 => V::String("Cyber WebGL".into()),
            0x9245 | 0x9246 if self.has("WEBGL_debug_renderer_info") => V::String(if p == 0x9245 { "Cyber Universe" } else { "Cyber software renderer" }.into()),
            0x0B91 => n(self.clear_stencil),
            0x0B92 => n(s.stencil[0].func),
            0x0B93 => n(s.stencil[0].mask),
            0x0B97 => n(s.stencil[0].reference),
            0x0B98 => n(s.stencil[0].write),
            0x0B94..=0x0B96 => n(s.stencil[0].ops[(p - 0x0B94) as usize]),
            0x8800 => n(s.stencil[1].func),
            0x8CA4 => n(s.stencil[1].mask),
            0x8CA3 => n(s.stencil[1].reference),
            0x8CA5 => n(s.stencil[1].write),
            0x8801..=0x8803 => n(s.stencil[1].ops[(p - 0x8801) as usize]),
            0x8069 => return id(self.units[self.unit][0]),
            0x8514 => return id(self.units[self.unit][1]),
            0x9240 => V::Bool(self.flip),
            0x9241 => V::Bool(self.premultiply),
            0x9243 => n(self.convert),
            0x0BA2 => list(s.viewport),
            0x84FF if self.has("EXT_texture_filter_anisotropic") => n(16),
            0x85B5 if v2 || self.has("OES_vertex_array_object") => return id(self.array),
            0x8824 | 0x8CDF if v2 || self.has("WEBGL_draw_buffers") => n(BUFFERS as u32),
            0x8825..=0x882C if v2 || self.has("WEBGL_draw_buffers") => {
                let k = (p - 0x8825) as usize;
                n(if self.draw_to == 0 { if k == 0 { self.back_draw } else { 0 } } else { self.framebuffers.get(&self.draw_to).and_then(|f| f.draw.get(k).copied()).unwrap_or(0) })
            }
            _ if !v2 => return Err(BAD_ENUM),
            0x8F36 | 0x8F37 | 0x8C8F => return id(at(if p == 0x8C8F { 0x8C8E } else { p })),
            0x88ED => return id(at(0x88EB)),
            0x88EF => return id(at(0x88EC)),
            0x8A28 => return id(at(0x8A11)),
            0x8CAA => return id(self.read_from),
            0x8C1D => return id(self.units[self.unit][3]),
            0x806A => return id(self.units[self.unit][2]),
            0x8919 => return id(self.unit_samplers[self.unit]),
            0x8E25 => return id(self.feedback),
            0x8E24 | 0x8E23 => V::Bool(self.feedbacks.get(&self.feedback).is_some_and(|f| if p == 0x8E24 { f.active } else { f.paused })),
            0x8C89 => V::Bool(self.caps.contains(&p)),
            0x0C02 => n(if self.read_from == 0 { self.back_read } else { self.framebuffers.get(&self.read_from).map_or(0, |f| f.read) }),
            0x8073 | 0x88FF => n(VOLUME_MAX),
            0x8B4A | 0x8B49 => n(UNIFORMS * 4),
            0x8B4B | 0x9122 | 0x9125 => n(VARYINGS * 4),
            0x8A2B | 0x8A2D => n(BLOCKS as u32 / 2),
            0x8A2E | 0x8A2F => n(BLOCKS as u32),
            0x8A30 => n(65536),
            0x8A31 | 0x8A33 => n(UNIFORMS * 4 + BLOCKS as i32 / 2 * 16384),
            0x8A34 => n(4),
            0x8904 => n(-8),
            0x8905 => n(7),
            0x8C80 => n(120),
            0x8C8A => n(128),
            0x8C8B => n(CAPTURES as u32),
            0x8D57 => n(4),
            0x84FD => n(2.0),
            0x80E8 | 0x80E9 => n(1 << 20),
            0x8D6B => n(u32::MAX - 1),
            0x9111 => n(0),
            0x9247 => n(0),
            0x0CF2 => n(self.unpack.row),
            0x0CF3 => n(self.unpack.skip_rows),
            0x0CF4 => n(self.unpack.skip_pixels),
            0x806D => n(self.unpack.skip_images),
            0x806E => n(self.unpack.height),
            0x0D02 => n(self.pack.row),
            0x0D03 => n(self.pack.skip_rows),
            0x0D04 => n(self.pack.skip_pixels),
            _ => return Err(BAD_ENUM),
        })
    }

    // ---- framebuffers

    fn draws_floats(&self, f: &Format) -> bool {
        if self.v2 {
            self.has("EXT_color_buffer_float") || (f.bits[0] == 16 && self.has("EXT_color_buffer_half_float"))
        } else if f.bits[0] == 16 {
            self.has("EXT_color_buffer_half_float")
        } else {
            self.has("WEBGL_color_buffer_float")
        }
    }
    fn image_of(&self, a: &Attached) -> Option<&Image> {
        match a.kind {
            1 => Some(&self.renderbuffers.get(&a.id)?.image),
            2 => self.textures.get(&a.id)?.faces.get(a.face as usize)?.get(a.level as usize),
            _ => None,
        }
        .filter(|i| i.w > 0 && i.h > 0 && (a.kind == 1 || a.layer < i.d))
    }
    fn status(&self, id: u32) -> u32 {
        if id == 0 {
            return COMPLETE;
        }
        let Some(f) = self.framebuffers.get(&id) else { return 0x8CDD };
        let (mut size, mut any) = (None, false);
        let mut samples = None;
        for (k, a) in f.at.iter().enumerate() {
            if a.kind == 0 {
                continue;
            }
            any = true;
            let Some(i) = self.image_of(a) else { return 0x8CD6 };
            let fits = match k {
                DEPTH_AT => matches!(i.format.kind, Kind::Depth | Kind::DepthStencil),
                STENCIL_AT => matches!(i.format.kind, Kind::Stencil | Kind::DepthStencil),
                _ => !matches!(i.format.kind, Kind::Depth | Kind::Stencil | Kind::DepthStencil) && (i.format.draw == 1 || (i.format.draw == 2 && self.draws_floats(i.format))),
            };
            if !fits {
                return 0x8CD6;
            }
            if size.is_some_and(|s| s != (i.w, i.h)) && !self.v2 {
                return 0x8CD9;
            }
            size = Some(size.map_or((i.w, i.h), |s: (u32, u32)| (s.0.min(i.w), s.1.min(i.h))));
            let n = if a.kind == 1 { self.renderbuffers.get(&a.id).map_or(0, |r| r.samples) } else { 0 };
            if samples.is_some_and(|s| s != n) {
                return 0x8D56;
            }
            samples = Some(n);
        }
        let (d, s) = (f.at[DEPTH_AT], f.at[STENCIL_AT]);
        if d.kind != 0 && s.kind != 0 && d != s {
            return 0x8CDD;
        }
        if any { COMPLETE } else { 0x8CD7 }
    }
    fn attachment_parameter(&self, target: u32, at: u32, p: u32) -> Result<V, u32> {
        let id = match target {
            0x8D40 => self.draw_to,
            0x8CA9 if self.v2 => self.draw_to,
            0x8CA8 if self.v2 => self.read_from,
            _ => return Err(BAD_ENUM),
        };
        if id == 0 {
            if !self.v2 {
                return Err(BAD_OPERATION);
            }
            let f = match at {
                0x0405 => Some(self.back.format),
                0x1801 | 0x1802 => self.back_depth.as_ref().map(|d| d.format),
                _ => return Err(BAD_ENUM),
            };
            return self.picture_parameter(f, p, at == 0x1802).or(match p {
                0x8CD0 => Ok(n(if f.is_some() { 0x8218 } else { 0 })),
                _ => Err(BAD_ENUM),
            });
        }
        let k = self.attachment(at)?;
        let f = self.framebuffers.get(&id).ok_or(BAD_OPERATION)?;
        let a = f.at[k[0]];
        if f.at[k[1]] != a {
            return Err(BAD_OPERATION);
        }
        if a.kind == 0 {
            return match p {
                0x8CD0 => Ok(n(0)),
                0x8CD1 if self.v2 => Ok(V::Null),
                _ => Err(if self.v2 { BAD_OPERATION } else { BAD_ENUM }),
            };
        }
        Ok(match p {
            0x8CD0 => n(if a.kind == 1 { 0x8D41 } else { 0x1702 }),
            0x8CD1 => V::List(vec![n(if a.kind == 1 { RENDERBUFFER } else { TEXTURE }), n(a.id)]),
            0x8CD2 if a.kind == 2 => n(a.level),
            0x8CD3 if a.kind == 2 => n(if self.textures.get(&a.id).is_some_and(|t| t.target == 0x8513) { 0x8515 + a.face } else { 0 }),
            0x8CD4 if a.kind == 2 && self.v2 => n(a.layer),
            _ => return self.picture_parameter(self.image_of(&a).map(|i| i.format), p, at == 0x8D20),
        })
    }
    fn picture_parameter(&self, f: Option<&'static Format>, p: u32, stencil: bool) -> Result<V, u32> {
        if !self.v2 && !(p == 0x8210 && self.has("EXT_sRGB")) && !(p == 0x8211) {
            return Err(BAD_ENUM);
        }
        let f = f.ok_or(BAD_OPERATION)?;
        let (c, d, s) = format_bits(f, true);
        Ok(n(match p {
            0x8210 => if f.srgb { 0x8C40 } else { 0x2601 },
            0x8211 => match f.kind {
                _ if stencil => 0x1405,
                Kind::Unorm | Kind::Depth | Kind::DepthStencil => if f.bits[0] == 32 { 0x1406 } else { 0x8C17 },
                Kind::Snorm => 0x8F9C,
                Kind::Float => 0x1406,
                Kind::Int => 0x1404,
                _ => 0x1405,
            },
            0x8212..=0x8215 => c[(p - 0x8212) as usize],
            0x8216 => d,
            0x8217 => s,
            _ => return Err(BAD_ENUM),
        }))
    }

    /// What `readPixels` and the copies read, and which layer.
    fn read_image(&self) -> Option<(&Image, u32)> {
        if self.read_from == 0 {
            return (self.back_read != 0).then_some((&self.back, 0));
        }
        let f = self.framebuffers.get(&self.read_from)?;
        let a = f.at.get(f.read.checked_sub(0x8CE0)? as usize)?;
        Some((self.image_of(a)?, a.layer))
    }
    fn readable(&mut self) -> Result<(), u32> {
        if self.read_from == 0 {
            self.begin_back();
        }
        if self.status(self.read_from) != COMPLETE {
            return Err(BAD_FRAMEBUFFER);
        }
        if self.read_image().is_none() { Err(BAD_OPERATION) } else { Ok(()) }
    }

    /// `only` = one attachment and its value, for `clearBuffer`.
    fn clear(&mut self, what: u32, only: Option<(usize, [u32; 4])>) -> Result<(), u32> {
        if self.status(self.draw_to) != COMPLETE {
            return Err(BAD_FRAMEBUFFER);
        }
        if self.caps.contains(&0x8C89) {
            return Ok(());
        }
        let mut job = self.targets();
        let (w, h) = (job.size[0], job.size[1]);
        let mut r = [0, 0, w, h];
        if self.caps.contains(&0x0C11) {
            let s = self.scissor;
            r = [s[0].max(0), s[1].max(0), s[0].saturating_add(s[2]).min(w), s[1].saturating_add(s[3]).min(h)];
        }
        let mut wrong = None;
        if r[0] < r[2] && r[1] < r[3] {
            let area = (r[2] - r[0]) as u64 * (r[3] - r[1]) as u64;
            self.work += area / 4;
            let rows = |i: &Image, layer: u32| (r[1]..r[3]).map(|y| (i.place(r[0] as u32, y as u32, layer), (r[2] - r[0]) as usize)).collect::<Vec<_>>();
            if what & 0x4000 != 0 {
                for (k, t) in job.colors.iter_mut().enumerate() {
                    let Some(t) = t else { continue };
                    if only.is_some_and(|o| o.0 != k) {
                        continue;
                    }
                    let whole = matches!(t.image.format.kind, Kind::Int | Kind::Uint);
                    let c = match only {
                        Some((_, v)) => v.map(f32::from_bits),
                        None if whole => {
                            wrong = Some(BAD_OPERATION);
                            continue;
                        }
                        None => self.clear_color,
                    };
                    let c = if t.image.format.srgb { [0, 1, 2, 3].map(|k| if k == 3 { c[3] } else { texture::to_srgb(c[k].clamp(0.0, 1.0)) }) } else { c };
                    let m = self.state.color_mask;
                    let quick = raster::as_bytes(&t.image, c);
                    for (at, len) in rows(&t.image, t.layer) {
                        if m == [true; 4]
                            && let Store::Bytes(v) = &mut t.image.store
                        {
                            if let Some(v) = v.get_mut(at..at + len) {
                                v.fill(quick);
                            }
                            continue;
                        }
                        for i in at..at + len {
                            let old = t.image.get(i);
                            t.image.put(i, [0, 1, 2, 3].map(|k| if m[k] { c[k] } else { old[k] }));
                        }
                    }
                }
            }
            if what & 0x100 != 0
                && self.state.depth_write
                && let Some(t) = &mut job.depth
            {
                let z = only.map_or(self.clear_depth, |o| f32::from_bits(o.1[0]).max(0.0).min(1.0));
                for (at, len) in rows(&t.image, t.layer) {
                    if let Store::Depth(v) = &mut t.image.store
                        && let Some(v) = v.get_mut(at..at + len)
                    {
                        v.fill(z);
                    }
                }
            }
            if what & 0x400 != 0
                && let Some(t) = if job.together { &mut job.depth } else { &mut job.stencil }
            {
                let m = self.state.stencil[0].write as u8;
                let s = only.map_or(self.clear_stencil, |o| o.1[1] as i32) as u8;
                for (at, len) in rows(&t.image, t.layer) {
                    if let Some(v) = t.image.stencil.get_mut(at..at + len) {
                        v.iter_mut().for_each(|v| *v = *v & !m | s & m);
                    }
                }
            }
        }
        self.put_back(job);
        wrong.map_or(Ok(()), Err)
    }
    fn clear_buffer(&mut self, what: u32, which: i32, v: [u32; 4], kind: u32) -> Result<(), u32> {
        let mask = match (what, kind) {
            (0x1800, 0..=2) => 0x4000,
            (0x1801, 0) => 0x100,
            (0x1802, 1) => 0x400,
            (0x84F9, 3) => 0x500,
            _ => return Err(BAD_ENUM),
        };
        if which < 0 || which >= if mask == 0x4000 { BUFFERS as i32 } else { 1 } {
            return Err(BAD_VALUE);
        }
        if self.status(self.draw_to) != COMPLETE {
            return Err(BAD_FRAMEBUFFER);
        }
        if mask == 0x4000 {
            // The kind must be that of the picture.
            let f = if self.draw_to == 0 { Some(self.back.format) } else { self.framebuffers.get(&self.draw_to).filter(|f| f.draw.get(which as usize).is_some_and(|d| *d != 0)).and_then(|f| self.image_of(&f.at[which as usize])).map(|i| i.format) };
            let need = match f.map(|f| f.kind) {
                Some(Kind::Int) => 1,
                Some(Kind::Uint) => 2,
                Some(_) => 0,
                None => return Ok(()),
            };
            if need != kind {
                return Err(BAD_OPERATION);
            }
        }
        let v = if mask == 0x400 { [0, v[0], 0, 0] } else { v };
        self.clear(mask, Some((which as usize, v)))
    }

    /// Takes the pictures that are drawn on now out of their places; `put_back` returns them.
    fn targets(&mut self) -> Targets {
        let mut t = Targets { from: self.draw_to, ..Targets::default() };
        if self.draw_to == 0 {
            self.begin_back();
            self.fresh = true;
            t.size = [self.back.w as i32, self.back.h as i32];
            t.drawn = self.back_draw != 0;
            let image = core::mem::replace(&mut self.back, Image::empty());
            t.colors.push(Some(raster::Target { image, layer: 0 }));
            t.depth = self.back_depth.take().map(|image| raster::Target { image, layer: 0 });
            t.together = true;
            if !t.drawn {
                t.hidden = t.colors.pop().flatten();
            }
            return t;
        }
        let Some(f) = self.framebuffers.get(&self.draw_to) else { return t };
        let (at, draw) = (f.at, f.draw.clone());
        t.at = at;
        t.size = [TEXTURE_MAX; 2];
        for a in &at {
            if let Some(i) = self.image_of(a) {
                t.size = [t.size[0].min(i.w as i32), t.size[1].min(i.h as i32)];
            }
        }
        for (k, d) in draw.iter().enumerate() {
            let a = at.get(k).copied().unwrap_or_default();
            // (One picture attached twice is drawn on only once.)
            let twice = at[..k].iter().any(|b| b.kind != 0 && b.kind == a.kind && b.id == a.id && b.level == a.level && b.face == a.face);
            t.colors.push(if *d == 0 || twice { None } else { self.take(&a) });
        }
        t.together = at[DEPTH_AT] == at[STENCIL_AT];
        t.depth = self.take(&at[DEPTH_AT]);
        if !t.together {
            t.stencil = self.take(&at[STENCIL_AT]);
        }
        t
    }
    fn slot(&mut self, a: &Attached) -> Option<&mut Image> {
        match a.kind {
            1 => self.renderbuffers.get_mut(&a.id).map(|r| &mut r.image),
            2 => self.textures.get_mut(&a.id)?.faces.get_mut(a.face as usize)?.get_mut(a.level as usize),
            _ => None,
        }
    }
    fn take(&mut self, a: &Attached) -> Option<raster::Target> {
        let layer = a.layer;
        let image = core::mem::replace(self.slot(a)?, Image::empty());
        Some(raster::Target { image, layer })
    }
    fn put_back(&mut self, t: Targets) {
        if t.from == 0 {
            let mut colors = t.colors;
            if let Some(c) = t.hidden.or_else(|| colors.pop().flatten()) {
                self.back = c.image;
            }
            self.back_depth = t.depth.map(|d| d.image);
            return;
        }
        for (k, c) in t.colors.into_iter().enumerate() {
            if let (Some(c), Some(s)) = (c, t.at.get(k).copied().and_then(|a| self.slot(&a))) {
                *s = c.image;
            }
        }
        for (a, d) in [(t.at[DEPTH_AT], t.depth), (t.at[STENCIL_AT], t.stencil)] {
            if let (Some(d), Some(s)) = (d, self.slot(&a)) {
                *s = d.image;
            }
        }
    }

    // ---- pictures

    /// The bytes that a new picture takes, if there is room for it.
    fn room(&self, f: &Format, w: u32, h: u32, d: u32) -> Result<usize, u32> {
        let pixel = match f.kind {
            Kind::Unorm if f.bits[0] <= 8 => 4,
            Kind::Depth => 4,
            Kind::DepthStencil => 5,
            Kind::Stencil => 1,
            _ => 16,
        };
        let n = w as usize * h as usize * d as usize * pixel;
        if self.memory + n > MEMORY { Err(NO_MEMORY) } else { Ok(n) }
    }
    /// The texture that a call for `target` is about, and which of its faces.
    fn image_target(&self, target: u32, three: bool) -> Result<(u32, usize), u32> {
        let (bind, face) = match target {
            0x0DE1 if !three => (0x0DE1, 0),
            0x8515..=0x851A if !three => (0x8513, (target - 0x8515) as usize),
            0x806F | 0x8C1A if three => (target, 0),
            _ => return Err(BAD_ENUM),
        };
        Ok((self.bound_texture(bind)?, face))
    }
    fn sides_fit(&self, target: u32, level: i32, s: [i32; 3]) -> Result<(), u32> {
        let deep = target == 0x806F;
        let most = if deep { VOLUME_MAX } else { TEXTURE_MAX };
        if level < 0 || level > most.ilog2() as i32 || s.iter().any(|x| *x < 0) {
            return Err(BAD_VALUE);
        }
        let here = most >> level;
        let layers = if target == 0x8C1A { VOLUME_MAX } else if deep { here } else { 1 };
        if s[0] > here || s[1] > here || s[2] > layers || ((0x8515..=0x851A).contains(&target) && s[0] != s[1]) {
            return Err(BAD_VALUE);
        }
        if !self.v2 && level > 0 && (!(s[0] as u32).is_power_of_two() && s[0] != 0 || !(s[1] as u32).is_power_of_two() && s[1] != 0) {
            return Err(BAD_VALUE);
        }
        Ok(())
    }
    fn set_level(&mut self, id: u32, face: usize, level: usize, image: Image) -> Result<(), u32> {
        let t = self.textures.get_mut(&id).ok_or(BAD_OPERATION)?;
        let list = t.faces.get_mut(face).ok_or(BAD_OPERATION)?;
        while list.len() <= level {
            list.push(Image::empty());
        }
        self.memory = self.memory.saturating_sub(list[level].bytes()) + image.bytes();
        list[level] = image;
        Ok(())
    }

    /// Are this type and format open to scripts here?
    fn type_known(&self, format: u32, kind: u32) -> Result<(), u32> {
        use texture::*;
        let v2 = self.v2;
        let types = matches!(kind, UBYTE | 0x8363 | 0x8033 | 0x8034)
            || match kind {
                FLOAT => v2 || self.has("OES_texture_float"),
                HALF => v2,
                HALF_OES => !v2 && self.has("OES_texture_half_float"),
                USHORT | UINT | 0x84FA => v2 || self.has("WEBGL_depth_texture"),
                BYTE | SHORT | INT | 0x8368 | 0x8C3B | 0x8C3E | 0x8DAD => v2,
                _ => false,
            };
        let formats = matches!(format, RGB | RGBA | ALPHA | LUM | LUM_A)
            || match format {
                DEPTH | DEPTH_STENCIL => v2 || self.has("WEBGL_depth_texture"),
                SRGB | SRGB_A => !v2 && self.has("EXT_sRGB"),
                RED | RG | 0x8D94 | 0x8228 | 0x8D98 | 0x8D99 => v2,
                _ => false,
            };
        if types && formats { Ok(()) } else { Err(BAD_ENUM) }
    }

    /// (three?, sub?, target, level, internal, x, y, z, w, h, d, border, format, type, what, kind of `what`)
    /// kinds: 0 = bytes or null, 1 = a place in the unpack buffer, 2 = a picture's bytes (red, green, blue, alpha) with its
    /// width and height after it.
    fn tex_call(&mut self, a: &[V]) -> Result<V, u32> {
        let i = |k: usize| num(a, k) as i32;
        let u = |k: usize| num(a, k) as u32;
        let (three, sub, target, level) = (i(0) != 0, i(1) != 0, u(2), i(3));
        let (at, size) = ([i(5), i(6), i(7)], [i(8), i(9), i(10)]);
        let (format, kind, source) = (u(12), u(13), u(15));
        let (id, face) = self.image_target(target, three)?;
        self.type_known(format, kind)?;
        self.sides_fit(target, level, if sub { size.map(|s| s.min(1)) } else { size })?;
        if sub && (size.iter().any(|s| *s < 0) || at.iter().any(|s| *s < 0)) {
            return Err(BAD_VALUE);
        }
        if !sub && i(11) != 0 {
            return Err(BAD_VALUE);
        }
        let Some((pixel, part)) = texture::pixel_size(format, kind) else { return Err(BAD_OPERATION) };
        let t = self.textures.get(&id).ok_or(BAD_OPERATION)?;
        let f = if sub {
            let m = t.faces.get(face).and_then(|l| l.get(level as usize)).filter(|m| m.format.gl != 0 && (m.w > 0 || self.v2)).ok_or(BAD_OPERATION)?;
            if at[0] as i64 + size[0] as i64 > m.w as i64 || at[1] as i64 + size[1] as i64 > m.h as i64 || at[2] as i64 + size[2] as i64 > m.d as i64 {
                return Err(BAD_VALUE);
            }
            let f = m.format;
            let same = if self.v2 { texture::format_for(f.gl, format, kind).is_some() || texture::format_for(format, format, kind).is_some_and(|x| x.gl == f.gl) } else { texture::format_for(format, format, kind).is_some_and(|x| x.gl == f.gl || (x.outer == f.outer && x.kind == f.kind)) };
            if !same || texture::compressed(f.gl) {
                return Err(BAD_OPERATION);
            }
            f
        } else {
            if t.fixed.is_some() {
                return Err(BAD_OPERATION);
            }
            let internal = u(4);
            if !self.v2 && internal != format {
                return Err(if matches!(internal, texture::RGB | texture::RGBA | texture::ALPHA | texture::LUM | texture::LUM_A) { BAD_OPERATION } else { BAD_VALUE });
            }
            let Some(f) = texture::format_for(internal, format, kind) else {
                let known = texture::sized(internal).is_some_and(|f| !texture::compressed(f.gl)) || matches!(internal, texture::RGB | texture::RGBA | texture::ALPHA | texture::LUM | texture::LUM_A | texture::DEPTH | texture::DEPTH_STENCIL);
                return Err(if known { BAD_OPERATION } else { BAD_VALUE });
            };
            if matches!(f.kind, Kind::Depth | Kind::DepthStencil) && (target == 0x806F || (!self.v2 && (target != 0x0DE1 || level != 0))) {
                return Err(BAD_OPERATION);
            }
            f
        };
        let (w, h, d) = (size[0] as usize, size[1] as usize, size[2] as usize);
        // Where the bytes are.
        let (p, mut start) = (self.unpack, 0);
        let from: Option<Vec<u8>>;
        let (row, high);
        let mut bytes: Option<&[u8]> = None;
        if source == 2 {
            let (sw, sh) = (u(16) as usize, u(17) as usize);
            row = sw * 4;
            high = sh;
            if self.v2 {
                start = p.skip_pixels as usize * 4 + p.skip_rows as usize * row;
                if p.skip_pixels as usize + w > sw || p.skip_rows as usize + h > sh {
                    return Err(BAD_OPERATION);
                }
            }
            bytes = data(a, 14);
        } else {
            let stored = self.bound.get(&0x88EC).copied().unwrap_or(0);
            if (stored != 0) != (source == 1) {
                return Err(BAD_OPERATION);
            }
            let across = if p.row > 0 { p.row as usize } else { w };
            row = (across * pixel).next_multiple_of(p.alignment as usize);
            high = if p.height > 0 && three { p.height as usize } else { h };
            start = p.skip_pixels as usize * pixel + p.skip_rows as usize * row + if three { p.skip_images as usize * row * high } else { 0 };
            if self.v2 && (p.skip_pixels as usize + w > across) {
                return Err(BAD_OPERATION);
            }
            let need = if w * h * d == 0 { 0 } else { start + ((d - 1) * high + h - 1) * row + w * pixel };
            if source == 1 {
                let o = num(a, 14);
                if o < 0.0 {
                    return Err(BAD_VALUE);
                }
                let o = o as usize;
                if o % part != 0 {
                    return Err(BAD_OPERATION);
                }
                from = Some(self.buffers.get(&stored).and_then(|b| b.data.get(o..o + need)).ok_or(BAD_OPERATION)?.to_vec());
                bytes = from.as_deref();
            } else if let Some(b) = data(a, 14) {
                if b.len() < need {
                    return Err(BAD_OPERATION);
                }
                bytes = Some(b);
            } else if sub {
                return Err(BAD_VALUE);
            }
        }
        let mut image = if sub {
            let t = self.textures.get_mut(&id).ok_or(BAD_OPERATION)?;
            core::mem::replace(&mut t.faces[face][level as usize], Image::empty())
        } else {
            self.room(f, w as u32, h as u32, d as u32)?;
            Image::new(f, w as u32, h as u32, d as u32)
        };
        let bytes_taken = image.bytes();
        if let Some(b) = bytes {
            self.work += (w * h * d) as u64 / 4;
            let straight = source != 2 && !self.premultiply && format == texture::RGBA && kind == texture::UBYTE && f.gl == texture::RGBA8;
            for z in 0..d {
                for y in 0..h {
                    let line = start + (z * high + y) * row;
                    let to = if self.flip && !three { h - 1 - y } else { y };
                    let o = image.place(at[0] as u32, (at[1] as usize + to) as u32, (at[2] as usize + z) as u32);
                    if straight && let Store::Bytes(v) = &mut image.store {
                        if let (Some(v), Some(s)) = (v.get_mut(o..o + w), b.get(line..line + 4 * w)) {
                            for (v, s) in v.iter_mut().zip(s.chunks_exact(4)) {
                                *v = [s[0], s[1], s[2], s[3]];
                            }
                        }
                        continue;
                    }
                    let mut again = Vec::new();
                    for x in 0..w {
                        let mut p = if source == 2 {
                            let s = b.get(line + 4 * x..line + 4 * x + 4).unwrap_or(&[0; 4]);
                            [s[0], s[1], s[2], s[3]].map(|v| v as f32 / 255.0)
                        } else {
                            texture::read_pixel(b.get(line + x * pixel..).unwrap_or(&[]), format, kind)
                        };
                        if self.premultiply && !matches!(f.kind, Kind::Int | Kind::Uint | Kind::Depth | Kind::DepthStencil) && source != 1 {
                            for k in 0..3 {
                                p[k] *= p[3];
                            }
                        }
                        if source == 2 {
                            // As if the script had given it in this format and type.
                            again.clear();
                            if matches!(f.kind, Kind::Uint) {
                                p = p.map(|v| f32::from_bits((v * 255.0 + 0.5) as u32));
                            }
                            texture::write_pixel(&mut again, p, format, kind);
                            p = texture::read_pixel(&again, format, kind);
                        }
                        if f.kind == Kind::DepthStencil {
                            if let Some(s) = image.stencil.get_mut(o + x) {
                                *s = p[1] as u8;
                            }
                        }
                        image.put(o + x, p);
                    }
                }
            }
        }
        if sub {
            let _ = bytes_taken;
            if let Some(s) = self.textures.get_mut(&id).and_then(|t| t.faces.get_mut(face)).and_then(|l| l.get_mut(level as usize)) {
                *s = image;
            }
        } else {
            self.set_level(id, face, level as usize, image)?;
        }
        Ok(V::Undefined)
    }

    /// (three?, sub?, target, level, format, x, y, z, w, h, d, border, bytes or place in the unpack buffer, size there)
    fn compressed_call(&mut self, a: &[V]) -> Result<V, u32> {
        let i = |k: usize| num(a, k) as i32;
        let u = |k: usize| num(a, k) as u32;
        let (three, sub, target, level, gl) = (i(0) != 0, i(1) != 0, u(2), i(3), u(4));
        let (at, size) = ([i(5), i(6), i(7)], [i(8), i(9), i(10)]);
        let (id, face) = self.image_target(target, three)?;
        if !self.compressed_known(gl) {
            return Err(BAD_ENUM);
        }
        self.sides_fit(target, level, if sub { size.map(|s| s.min(1)) } else { size })?;
        if i(11) != 0 || at.iter().any(|x| *x < 0) || size.iter().any(|x| *x < 0) {
            return Err(BAD_VALUE);
        }
        if target == 0x806F {
            return Err(BAD_OPERATION);
        }
        let held;
        let bytes = match data(a, 12) {
            Some(b) => b,
            None => {
                let o = num(a, 12).max(0.0) as usize;
                let b = self.bound.get(&0x88EC).and_then(|b| self.buffers.get(b)).ok_or(BAD_OPERATION)?;
                held = b.data.get(o..o + u(13) as usize).ok_or(BAD_OPERATION)?.to_vec();
                &held
            }
        };
        let block = if matches!(gl, 0x83F0 | 0x83F1 | 0x8C4C | 0x8C4D) { 8 } else { 16 };
        let (w, h, d) = (size[0] as u32, size[1] as u32, size[2] as u32);
        let each = (w.div_ceil(4) * h.div_ceil(4)) as usize * block;
        if bytes.len() != each * d as usize {
            return Err(BAD_VALUE);
        }
        let t = self.textures.get(&id).ok_or(BAD_OPERATION)?;
        if sub {
            let m = t.faces.get(face).and_then(|l| l.get(level as usize)).filter(|m| m.w > 0).ok_or(BAD_OPERATION)?;
            if at[0] as u32 + w > m.w || at[1] as u32 + h > m.h || at[2] as u32 + d > m.d {
                return Err(BAD_VALUE);
            }
            let edge = |x: i32, n: u32, all: u32| x % 4 != 0 || (n % 4 != 0 && x as u32 + n != all);
            if m.format.gl != gl || edge(at[0], w, m.w) || edge(at[1], h, m.h) {
                return Err(BAD_OPERATION);
            }
        } else {
            if t.fixed.is_some() || (level == 0 && (w % 4 != 0 || h % 4 != 0)) {
                return Err(BAD_OPERATION);
            }
            let f = texture::sized(gl).ok_or(BAD_ENUM)?;
            self.room(f, w, h, d)?;
            self.set_level(id, face, level as usize, Image::new(f, w, h, d))?;
        }
        self.work += (w * h * d) as u64 / 4;
        if let Some(m) = self.textures.get_mut(&id).and_then(|t| t.faces.get_mut(face)).and_then(|l| l.get_mut(level as usize))
            && each > 0
        {
            for (z, b) in bytes.chunks_exact(each).enumerate() {
                texture::blocks(gl, w, h, b, m, at[0] as u32, at[1] as u32, at[2] as u32 + z as u32);
            }
        }
        Ok(V::Undefined)
    }
    fn compressed_known(&self, gl: u32) -> bool {
        (matches!(gl, 0x83F0..=0x83F3) && self.has("WEBGL_compressed_texture_s3tc")) || (matches!(gl, 0x8C4C..=0x8C4F) && self.has("WEBGL_compressed_texture_s3tc_srgb"))
    }

    fn storage(&mut self, three: u32, target: u32, levels: i32, gl: u32, s: [i32; 3]) -> Result<V, u32> {
        let three = three != 0;
        if if three { !matches!(target, 0x806F | 0x8C1A) } else { !matches!(target, 0x0DE1 | 0x8513) } {
            return Err(BAD_ENUM);
        }
        let f = texture::sized(gl).filter(|f| f.gl < 0xF0000 && f.kind != Kind::Stencil && !matches!(f.gl, texture::ALPHA | texture::LUM | texture::LUM_A) && (!texture::compressed(gl) || self.compressed_known(gl))).ok_or(BAD_ENUM)?;
        if levels < 1 || s.iter().any(|x| *x < 1) {
            return Err(BAD_VALUE);
        }
        self.sides_fit(target, 0, s)?;
        if target == 0x8513 && s[0] != s[1] {
            return Err(BAD_VALUE);
        }
        let deep = target == 0x806F;
        let top = s[0].max(s[1]).max(if deep { s[2] } else { 1 });
        if levels as u32 > top.ilog2() + 1 || (deep && (matches!(f.kind, Kind::Depth | Kind::DepthStencil) || texture::compressed(gl))) {
            return Err(BAD_OPERATION);
        }
        let id = self.bound_texture(target)?;
        let faces = match self.textures.get(&id) {
            Some(t) if t.fixed.is_none() => t.faces.len(),
            _ => return Err(BAD_OPERATION),
        };
        for face in 0..faces {
            for l in 0..levels {
                let m = |x: i32| (x >> l).max(1) as u32;
                let d = if deep { m(s[2]) } else { s[2] as u32 };
                self.room(f, m(s[0]), m(s[1]), d)?;
                self.set_level(id, face, l as usize, Image::new(f, m(s[0]), m(s[1]), d))?;
            }
        }
        if let Some(t) = self.textures.get_mut(&id) {
            t.fixed = Some(levels as u32);
        }
        Ok(V::Undefined)
    }

    fn copy_image(&mut self, target: u32, level: i32, internal: u32, r: [i32; 4], border: i32) -> Result<V, u32> {
        let (id, face) = self.image_target(target, false)?;
        let old = matches!(internal, texture::RGB | texture::RGBA | texture::ALPHA | texture::LUM | texture::LUM_A);
        if !old && !(self.v2 && texture::sized(internal).is_some_and(|f| f.gl < 0xF0000 && !texture::compressed(f.gl))) {
            return Err(BAD_ENUM);
        }
        self.sides_fit(target, level, [r[2], r[3], 1])?;
        if border != 0 {
            return Err(BAD_VALUE);
        }
        self.readable()?;
        let from = self.read_image().ok_or(BAD_OPERATION)?.0.format;
        let parts = |f: &Format| f.bits.map(|b| b > 0);
        let f = if old {
            // The new picture is as exact as the one it comes from.
            let need = match internal {
                texture::RGB => [true, true, true, false],
                texture::RGBA => [true; 4],
                texture::ALPHA => [false, false, false, true],
                texture::LUM => [true, false, false, false],
                _ => [true, false, false, true],
            };
            if matches!(from.kind, Kind::Int | Kind::Uint) || (0..4).any(|k| need[k] && !parts(from)[k]) {
                return Err(BAD_OPERATION);
            }
            let half = from.kind == Kind::Float && from.bits[0] == 16;
            match (internal, from.gl) {
                (texture::RGBA, g) => texture::sized(g),
                (texture::RGB, 0x8058 | 0x8051 | 0x8C43) => texture::sized(if from.srgb { 0x8C41 } else { 0x8051 }),
                (texture::RGB, 0x8D62 | 0x8056 | 0x8057) => texture::sized(0x8D62),
                (texture::RGB, _) if from.kind == Kind::Float => texture::sized(if half { 0x881B } else { 0x8815 }),
                (x, _) if from.kind == Kind::Float => texture::format_for(x, x, if half { texture::HALF } else { texture::FLOAT }),
                (x, _) => texture::format_for(x, x, texture::UBYTE),
            }
            .ok_or(BAD_OPERATION)?
        } else {
            let f = texture::sized(internal).ok_or(BAD_ENUM)?;
            let exact = (0..4).all(|k| f.bits[k] == 0 || f.bits[k] == from.bits[k]);
            if f.kind != from.kind || f.srgb != from.srgb || !exact {
                return Err(BAD_OPERATION);
            }
            f
        };
        if self.textures.get(&id).is_some_and(|t| t.fixed.is_some()) {
            return Err(BAD_OPERATION);
        }
        self.room(f, r[2] as u32, r[3] as u32, 1)?;
        let mut image = Image::new(f, r[2] as u32, r[3] as u32, 1);
        self.copy_into(&mut image, [0; 3], r);
        self.set_level(id, face, level as usize, image)?;
        Ok(V::Undefined)
    }
    fn copy_into(&mut self, image: &mut Image, at: [u32; 3], r: [i32; 4]) {
        let mut work = 0;
        if let Some((s, layer)) = self.read_image() {
            for y in 0..r[3] {
                let sy = r[1].saturating_add(y);
                if sy < 0 || sy >= s.h as i32 {
                    continue;
                }
                for x in 0..r[2] {
                    let sx = r[0].saturating_add(x);
                    if sx < 0 || sx >= s.w as i32 {
                        continue;
                    }
                    let mut p = s.get(s.place(sx as u32, sy as u32, layer));
                    match image.format.outer {
                        texture::LUM => p = [p[0], p[0], p[0], 1.0],
                        texture::LUM_A => p = [p[0], p[0], p[0], p[3]],
                        _ => {}
                    }
                    let i = image.place(at[0] + x as u32, at[1] + y as u32, at[2]);
                    image.put(i, p);
                }
            }
            work = r[2] as u64 * r[3] as u64 / 4;
        }
        self.work += work;
    }
    fn copy_sub(&mut self, target: u32, level: i32, at: [i32; 3], r: [i32; 4], three: bool) -> Result<V, u32> {
        let (id, face) = self.image_target(target, three)?;
        if level < 0 || at.iter().any(|x| *x < 0) || r[2] < 0 || r[3] < 0 {
            return Err(BAD_VALUE);
        }
        self.readable()?;
        let from = self.read_image().ok_or(BAD_OPERATION)?.0.format;
        let m = self.textures.get(&id).and_then(|t| t.faces.get(face)).and_then(|l| l.get(level as usize)).filter(|m| m.w > 0).ok_or(BAD_OPERATION)?;
        if at[0] as i64 + r[2] as i64 > m.w as i64 || at[1] as i64 + r[3] as i64 > m.h as i64 || at[2] as i64 >= m.d as i64 {
            return Err(BAD_VALUE);
        }
        let whole = |f: &Format| if matches!(f.kind, Kind::Int | Kind::Uint) { f.kind as u8 + 1 } else { 0 };
        if whole(m.format) != whole(from) || matches!(m.format.kind, Kind::Depth | Kind::DepthStencil) || texture::compressed(m.format.gl) || (0..4).any(|k| m.format.bits[k] > 0 && from.bits[k] == 0 && !(m.format.outer == texture::LUM && k > 0) && !(m.format.outer == texture::LUM_A && (k == 1 || k == 2))) {
            return Err(BAD_OPERATION);
        }
        let Some(slot) = self.textures.get_mut(&id).and_then(|t| t.faces.get_mut(face)).and_then(|l| l.get_mut(level as usize)) else { return Err(BAD_OPERATION) };
        let mut image = slot.clone();
        self.copy_into(&mut image, at.map(|x| x as u32), r);
        if let Some(s) = self.textures.get_mut(&id).and_then(|t| t.faces.get_mut(face)).and_then(|l| l.get_mut(level as usize)) {
            *s = image;
        }
        Ok(V::Undefined)
    }

    fn mipmap(&mut self, target: u32) -> Result<V, u32> {
        let id = self.bound_texture(target)?;
        let t = self.textures.get(&id).ok_or(BAD_OPERATION)?;
        let base = t.base as usize;
        let first = t.faces.first().and_then(|l| l.get(base)).filter(|m| m.w > 0).ok_or(BAD_OPERATION)?;
        let f = first.format;
        let uneven = !first.w.is_power_of_two() || !first.h.is_power_of_two();
        let odd = t.faces.iter().any(|l| l.get(base).is_none_or(|m| (m.w, m.h) != (first.w, first.h) || m.format.gl != f.gl));
        let fine = f.filter && !matches!(f.kind, Kind::Depth | Kind::DepthStencil | Kind::Int | Kind::Uint) || (f.kind == Kind::Float && self.has("OES_texture_float_linear") && !self.v2);
        if !fine || texture::compressed(f.gl) || (f.srgb && !self.v2) || (uneven && !self.v2) || odd || (self.v2 && f.srgb && f.draw == 0) {
            return Err(BAD_OPERATION);
        }
        let deep = target == 0x806F;
        let top = first.w.max(first.h).max(if deep { first.d } else { 1 });
        let mut last = base + top.ilog2() as usize;
        last = last.min(t.last as usize);
        if let Some(n) = t.fixed {
            last = last.min(n as usize - 1);
        }
        let faces = t.faces.len();
        for face in 0..faces {
            for l in base + 1..=last {
                let Some(m) = self.textures.get(&id).and_then(|t| t.faces[face].get(l - 1)) else { break };
                self.work += (m.w * m.h * m.d) as u64 / 2;
                let s = texture::smaller(m, deep, &self.srgb);
                self.set_level(id, face, l, s)?;
            }
        }
        Ok(V::Undefined)
    }

    /// (x, y, w, h, format, type, the bytes there now or a place in the pack buffer, the size of one element)
    fn read_pixels(&mut self, a: &[V]) -> Result<V, u32> {
        let i = |k: usize| num(a, k) as i32;
        let (format, kind) = (num(a, 4) as u32, num(a, 5) as u32);
        let (w, h) = (i(2), i(3));
        let stored = self.bound.get(&0x88EB).copied().unwrap_or(0);
        let inside = data(a, 6).is_none() && matches!(a.get(6), Some(V::Number(_)));
        if inside != (stored != 0) {
            return Err(BAD_OPERATION);
        }
        if !inside && data(a, 6).is_none() {
            return Err(BAD_VALUE);
        }
        if w < 0 || h < 0 {
            return Err(BAD_VALUE);
        }
        let (pixel, part) = match texture::pixel_size(format, kind) {
            Some(p) if !matches!(format, texture::DEPTH | texture::DEPTH_STENCIL) => p,
            Some(_) => return Err(BAD_ENUM),
            None if texture::channels(format).is_none() || !matches!(kind, 0x1400..=0x1406 | 0x140B | 0x8D61 | 0x8363 | 0x8033 | 0x8034 | 0x8368 | 0x8C3B | 0x8C3E) => return Err(BAD_ENUM),
            None => return Err(BAD_OPERATION),
        };
        self.readable()?;
        let (image, layer) = self.read_image().ok_or(BAD_OPERATION)?;
        let f = image.format;
        let usual = match f.kind {
            Kind::Int => (texture::RGBA_I, texture::INT),
            Kind::Uint => (texture::RGBA_I, texture::UINT),
            Kind::Float => (texture::RGBA, texture::FLOAT),
            _ => (texture::RGBA, texture::UBYTE),
        };
        let also = f.gl == 0x8059 && (format, kind) == (texture::RGBA, 0x8368);
        let half = f.kind == Kind::Float && f.bits[0] <= 16 && format == texture::RGBA && matches!(kind, texture::HALF | texture::HALF_OES);
        if (format, kind) != usual && (format, kind) != read_as(f) && !also && !half {
            return Err(BAD_OPERATION);
        }
        // The size of the elements must be that of the type.
        if !inside && num(a, 7) as usize != 0 && num(a, 7) as usize != part {
            return Err(BAD_OPERATION);
        }
        let p = self.pack;
        let across = if p.row > 0 { p.row as usize } else { w as usize };
        if p.skip_pixels as usize + w as usize > across {
            return Err(BAD_OPERATION);
        }
        let row = (across * pixel).next_multiple_of(p.alignment as usize);
        let start = p.skip_pixels as usize * pixel + p.skip_rows as usize * row;
        let need = if w == 0 || h == 0 { 0 } else { start + (h as usize - 1) * row + w as usize * pixel };
        let at = if inside { num(a, 6).max(0.0) as usize } else { 0 };
        if inside && at % part != 0 {
            return Err(BAD_OPERATION);
        }
        let mut out = if inside { self.buffers.get(&stored).map(|b| b.data.clone()).unwrap_or_default() } else { data(a, 6).unwrap_or(&[]).to_vec() };
        if out.len() < at + need {
            return Err(BAD_OPERATION);
        }
        let mut line = Vec::new();
        for y in 0..h {
            let sy = i(1).saturating_add(y);
            if sy < 0 || sy >= image.h as i32 {
                continue;
            }
            for x in 0..w {
                let sx = i(0).saturating_add(x);
                if sx < 0 || sx >= image.w as i32 {
                    continue;
                }
                let s = image.place(sx as u32, sy as u32, layer);
                let o = at + start + y as usize * row + x as usize * pixel;
                let Some(to) = out.get_mut(o..o + pixel) else { continue };
                if let (Store::Bytes(v), true) = (&image.store, kind == texture::UBYTE && format == texture::RGBA) {
                    to.copy_from_slice(&v.get(s).copied().unwrap_or([0; 4]));
                    continue;
                }
                line.clear();
                texture::write_pixel(&mut line, image.get(s), format, kind);
                to.copy_from_slice(&line);
            }
        }
        self.work += w as u64 * h as u64 / 4;
        if inside {
            if let Some(b) = self.buffers.get_mut(&stored) {
                b.data = out;
            }
            return Ok(V::Undefined);
        }
        Ok(V::Bytes(out))
    }

    fn blit(&mut self, s: [i32; 4], d: [i32; 4], mask: u32, filter: u32) -> Result<V, u32> {
        if mask & !0x4500 != 0 {
            return Err(BAD_VALUE);
        }
        if !matches!(filter, 0x2600 | 0x2601) {
            return Err(BAD_ENUM);
        }
        if mask & 0x500 != 0 && filter == 0x2601 {
            return Err(BAD_OPERATION);
        }
        if self.read_from == 0 || self.draw_to == 0 {
            self.begin_back();
        }
        if self.status(self.read_from) != COMPLETE || self.status(self.draw_to) != COMPLETE {
            return Err(BAD_FRAMEBUFFER);
        }
        let samples = |g: &Self, id: u32| g.framebuffers.get(&id).and_then(|f| f.at.iter().find(|a| a.kind == 1).and_then(|a| g.renderbuffers.get(&a.id))).map_or(0, |r| r.samples);
        if samples(self, self.draw_to) > 0 || (samples(self, self.read_from) > 0 && s != d) {
            return Err(BAD_OPERATION);
        }
        if self.read_from == self.draw_to {
            return Err(BAD_OPERATION);
        }
        let ds = |g: &Self, id: u32, at: usize| -> Option<(Image, u32)> {
            if id == 0 { g.back_depth.clone().map(|i| (i, 0)) } else { g.framebuffers.get(&id).and_then(|f| g.image_of(&f.at[at]).map(|i| (i.clone(), f.at[at].layer))) }
        };
        let color = if mask & 0x4000 != 0 { self.read_image().map(|(i, l)| (i.clone(), l)) } else { None };
        let depth = if mask & 0x100 != 0 { ds(self, self.read_from, DEPTH_AT) } else { None };
        let stencil = if mask & 0x400 != 0 { ds(self, self.read_from, STENCIL_AT) } else { None };
        let mut t = self.targets();
        let mut wrong = None;
        let mut lim = [0, 0, t.size[0], t.size[1]];
        if self.caps.contains(&0x0C11) {
            let c = self.scissor;
            lim = [c[0].max(0), c[1].max(0), c[0].saturating_add(c[2]).min(lim[2]), c[1].saturating_add(c[3]).min(lim[3])];
        }
        let (x0, x1, y0, y1) = (d[0].min(d[2]).max(lim[0]), d[0].max(d[2]).min(lim[2]), d[1].min(d[3]).max(lim[1]), d[1].max(d[3]).min(lim[3]));
        let (kx, ky) = ((s[2] as f64 - s[0] as f64) / (d[2] as f64 - d[0] as f64), (s[3] as f64 - s[1] as f64) / (d[3] as f64 - d[1] as f64));
        let from = |x: i32, y: i32| ((x as f64 + 0.5 - d[0] as f64) * kx + s[0] as f64, (y as f64 + 0.5 - d[1] as f64) * ky + s[1] as f64);
        let near = |v: f64, n: u32| if v < 0.0 || v >= n as f64 { None } else { Some(v as u32) };
        if let Some((src, layer)) = &color {
            for c in t.colors.iter_mut().flatten() {
                let whole = |f: &Format| if matches!(f.kind, Kind::Int | Kind::Uint) { f.kind as u8 + 1 } else { 0 };
                if whole(src.format) != whole(c.image.format) || (whole(src.format) != 0 && filter == 0x2601) {
                    wrong = Some(BAD_OPERATION);
                    continue;
                }
                for y in y0..y1 {
                    for x in x0..x1 {
                        let (u, v) = from(x, y);
                        let (Some(sx), Some(sy)) = (near(u, src.w), near(v, src.h)) else { continue };
                        let p = if filter == 0x2601 && (kx.abs() != 1.0 || ky.abs() != 1.0) {
                            let (fu, fv) = ((u - 0.5).max(0.0), (v - 0.5).max(0.0));
                            let (a, b) = ((fu - fu as u32 as f64) as f32, (fv - fv as u32 as f64) as f32);
                            let (i, j) = (fu as u32, fv as u32);
                            let g = |x: u32, y: u32| src.get(src.place(x.min(src.w - 1), y.min(src.h - 1), *layer));
                            let q = [g(i, j), g(i + 1, j), g(i, j + 1), g(i + 1, j + 1)];
                            core::array::from_fn(|k| (q[0][k] * (1.0 - a) + q[1][k] * a) * (1.0 - b) + (q[2][k] * (1.0 - a) + q[3][k] * a) * b)
                        } else {
                            src.get(src.place(sx, sy, *layer))
                        };
                        let i = c.image.place(x as u32, y as u32, c.layer);
                        c.image.put(i, p);
                    }
                }
            }
        }
        for (src, is_depth) in [(&depth, true), (&stencil, false)] {
            let Some((src, layer)) = src else { continue };
            let Some(to) = (if is_depth || t.together { &mut t.depth } else { &mut t.stencil }) else { continue };
            if src.format.gl != to.image.format.gl {
                wrong = Some(BAD_OPERATION);
                continue;
            }
            for y in y0..y1 {
                for x in x0..x1 {
                    let (u, v) = from(x, y);
                    let (Some(sx), Some(sy)) = (near(u, src.w), near(v, src.h)) else { continue };
                    let (i, j) = (to.image.place(x as u32, y as u32, to.layer), src.place(sx, sy, *layer));
                    if is_depth {
                        to.image.put(i, src.get(j));
                    } else if let (Some(a), Some(b)) = (to.image.stencil.get_mut(i), src.stencil.get(j)) {
                        *a = *b;
                    }
                }
            }
        }
        self.work += (x1 - x0).max(0) as u64 * (y1 - y0).max(0) as u64 / 2;
        self.put_back(t);
        wrong.map_or(Ok(V::Undefined), Err)
    }
}

#[derive(Default)]
struct Targets {
    from: u32,
    at: [Attached; 18],
    colors: Vec<Option<raster::Target>>,
    /// The canvas, when `drawBuffers` says that nothing goes there.
    hidden: Option<raster::Target>,
    drawn: bool,
    depth: Option<raster::Target>,
    stencil: Option<raster::Target>,
    together: bool,
    size: [i32; 2],
}

fn sides(face: u32) -> Result<core::ops::Range<usize>, u32> {
    Ok(match face {
        0x0404 => 0..1,
        0x0405 => 1..2,
        0x0408 => 0..2,
        _ => return Err(BAD_ENUM),
    })
}

/// Bits of colour, depth, stencil.
fn format_bits(f: &Format, there: bool) -> ([u32; 4], u32, u32) {
    let b = f.bits.map(|b| b as u32);
    if !there {
        return ([0; 4], 0, 0);
    }
    match f.kind {
        Kind::Depth => ([0; 4], b[0], 0),
        Kind::DepthStencil | Kind::Stencil => ([0; 4], b[0], b[1]),
        _ => (b, 0, 0),
    }
}

/// The second format and type that `readPixels` takes for a picture.
fn read_as(f: &Format) -> (u32, u32) {
    let kind = match f.gl {
        0x8D62 => 0x8363,
        0x8056 => 0x8033,
        0x8057 => 0x8034,
        _ => f.types.first().copied().unwrap_or(texture::UBYTE),
    };
    (f.outer, kind)
}

fn packed(kind: u32) -> bool {
    matches!(kind, 0x8368 | 0x8D9F)
}
fn attrib_size(kind: u32) -> Option<u32> {
    Some(match kind {
        texture::BYTE | texture::UBYTE => 1,
        texture::SHORT | texture::USHORT | texture::HALF => 2,
        texture::INT | texture::UINT | texture::FLOAT | 0x8368 | 0x8D9F => 4,
        _ => return None,
    })
}

fn set_look(l: &mut Look, name: u32, f: f32, i: i32, v2: bool) -> Result<(), u32> {
    let v = i as u32;
    match name {
        0x2801 if matches!(v, 0x2600 | 0x2601 | 0x2700..=0x2703) => l.min = v,
        0x2800 if matches!(v, 0x2600 | 0x2601) => l.mag = v,
        0x2802 | 0x2803 if matches!(v, 0x2901 | 0x812F | 0x8370) => l.wrap[(name - 0x2802) as usize] = v,
        0x8072 if v2 && matches!(v, 0x2901 | 0x812F | 0x8370) => l.wrap[2] = v,
        0x813A if v2 => l.min_lod = f,
        0x813B if v2 => l.max_lod = f,
        0x884C if v2 && matches!(v, 0 | 0x884E) => l.compare = v != 0,
        0x884D if v2 && (0x0200..=0x0207).contains(&v) => l.func = v,
        0x84FE => l.aniso = f,
        _ => return Err(BAD_ENUM),
    }
    Ok(())
}
fn get_look(l: &Look, name: u32, v2: bool) -> Option<V> {
    Some(match name {
        0x2801 => n(l.min),
        0x2800 => n(l.mag),
        0x2802 => n(l.wrap[0]),
        0x2803 => n(l.wrap[1]),
        0x8072 if v2 => n(l.wrap[2]),
        0x813A if v2 => n(l.min_lod),
        0x813B if v2 => n(l.max_lod),
        0x884C if v2 => n(if l.compare { 0x884E } else { 0 }),
        0x884D if v2 => n(l.func),
        0x84FE => n(l.aniso),
        _ => return None,
    })
}
