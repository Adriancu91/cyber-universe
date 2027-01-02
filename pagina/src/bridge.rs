//! The bridge: gives the prelude (`js/*.js`) its small set of functions over [`Pagina`], and runs the page's
//! scripts, timers and jobs. A call with a wrong node number answers with a neutral value; it never panics.

use crate::selectors::{self, Ctx, List};
use crate::local::{Local, LocalData, is_local};
use crate::serialize;
use crate::tree::*;
use crate::encoding;
use crate::cache::CacheMode;
use crate::cookies::From;
use crate::curat::Rules;
use crate::html::{self, Parser};
use crate::desen::{self, Drawings, Edge, Paint, Picture};
use crate::sunet::{self, Audio, Event, Sound, Stop, Wave};
use crate::webgl;
use crate::importmap::ImportMap;
use crate::{brotli, comprimare, cripto, sha2};
use crate::url::{self, Url};
use crate::loading::{How, Loader, News};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use crate::media::{Piece, Track};
use cyber_js::{Engine, Host, HostValue as V, JsError, Limits, Prelude};

/// The prelude, in the order it runs. All files share one function scope.
const PRELUDE: &[&str] = &[
    include_str!("js/00-baza.js"),
    include_str!("js/10-evenimente.js"),
    include_str!("js/20-noduri.js"),
    include_str!("js/29-css.js"),
    include_str!("js/29-inceput.js"),
    include_str!("js/30-elemente.js"),
    include_str!("js/31-campuri.js"),
    include_str!("js/31-oglinda.js"),
    include_str!("js/32-proprii.js"),
    include_str!("js/34-svg.js"),
    include_str!("js/35-svg-text.js"),
    include_str!("js/36-smil.js"),
    include_str!("js/37-svg-atins.js"),
    include_str!("js/33-ferestre.js"),
    include_str!("js/33-focus.js"),
    include_str!("js/40-documente.js"),
    include_str!("js/45-xpath.js"),
    include_str!("js/50-intervale.js"),
    include_str!("js/51-intervale-campuri.js"),
    include_str!("js/60-cadre.js"),
    include_str!("js/61-istoric.js"),
    include_str!("js/61-campuri.js"),
    include_str!("js/62-politica.js"),
    include_str!("js/63-permisiuni.js"),
    include_str!("js/64-incredere.js"),
    include_str!("js/65-curat.js"),
    include_str!("js/70-retea.js"),
    include_str!("js/71-fluxuri.js"),
    include_str!("js/88-ecran.js"),
    include_str!("js/88-casete.js"),
    include_str!("js/88-acoperit.js"),
    include_str!("js/88-colturi.js"),
    include_str!("js/88-fonturi.js"),
    include_str!("js/89-timpi.js"),
    include_str!("js/89-masuri.js"),
    include_str!("js/90-fereastra.js"),
    include_str!("js/91-lungi.js"),
    include_str!("js/92-navigare.js"),
    include_str!("js/72-socket.js"),
    include_str!("js/73-integritate.js"),
    include_str!("js/73-despartire.js"),
    include_str!("js/73-sursa.js"),
    include_str!("js/74-incarcare.js"),
    include_str!("js/75-stiluri.js"),
    include_str!("js/76-poze.js"),
    include_str!("js/81-transfer.js"),
    include_str!("js/81-intrari.js"),
    include_str!("js/79-chei.js"),
    include_str!("js/80-diverse.js"),
    include_str!("js/85-intl.js"),
    include_str!("js/86-baze.js"),
    include_str!("js/89-animatii.js"),
    include_str!("js/89-miscari.js"),
    include_str!("js/77-tipat.js"),
    include_str!("js/87-canvas.js"),
    include_str!("js/87-cadre-film.js"),
    include_str!("js/87-bucati.js"),
    include_str!("js/87-date-sunet.js"),
    include_str!("js/87-decodor-sunet.js"),
    include_str!("js/87-codor-sunet.js"),
    include_str!("js/87-decodor.js"),
    include_str!("js/87-codor.js"),
    include_str!("js/87-webgl-nume.js"),
    include_str!("js/87-webgl.js"),
    include_str!("js/87-sunet.js"),
    include_str!("js/87-media.js"),
    include_str!("js/87-vtt.js"),
    include_str!("js/87-sursa-media.js"),
    include_str!("js/87-fereastruica.js"),
    include_str!("js/93-marunte.js"),
    include_str!("js/93-disc.js"),
    include_str!("js/93-omul.js"),
    include_str!("js/93-tipar.js"),
    include_str!("js/93-aude.js"),
    include_str!("js/93-fonturi.js"),
    include_str!("js/93-pipeta.js"),
    include_str!("js/94-nefolosite.js"),
    include_str!("js/94-scris.js"),
    include_str!("js/94-tras.js"),
    include_str!("js/94-servicii.js"),
    include_str!("js/94-avize.js"),
    include_str!("js/94-acces.js"),
    include_str!("js/94-conturi.js"),
    include_str!("js/94-curatare.js"),
    include_str!("js/94-toate.js"),
    include_str!("js/94-priviri.js"),
    include_str!("js/94-voce.js"),
    include_str!("js/95-intrare.js"),
    include_str!("js/95-grup.js"),
    include_str!("js/95-lista.js"),
    include_str!("js/95-raspunsuri.js"),
    include_str!("js/95-camp.js"),
    include_str!("js/95-data.js"),
    include_str!("js/96-acces.js"),
    include_str!("js/96-reactii.js"),
    include_str!("js/97-lucratori.js"),
    include_str!("js/98-sunet-lucratori.js"),
];

macro_rules! ops {
    ($($name:ident),* $(,)?) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy)]
        enum Op { $($name),* }
        const OPS: &[(&str, Op)] = &[$((stringify!($name), Op::$name)),*];
    };
}

ops!(
    kind, parent, first, last, next, prev, owner, name, data, setData, ids, create, newDoc, insert, remove, adopt, attr, attrNs, attrs, setAttr,
    removeAttr, query, matches, byTag, byClass, byAttr, contains, order, text, content, shadow, parseFragment, parseDoc, children, kids, firstByAttr, named, childCount, log, now,
    url, resolve, index, on, isHtml, quirks, html, xml, validName, pseudoAttrs, rects, style, viewport, scroll, setScroll, redraw, forget, loadText, rootOf, elements, hit, byTags, watch, target, urlParse, urlSet, utf8, decode, began, pageEncoding, decodePart, encodeText, encoding, percentDecode, percentBytes, hash, crypto, pack, request, cancel, requestNow, stored, store, cookies, setCookie, navigate, historyChanged, historyGo, historyOthers, random, sheet, sheetText, image, socketOpen, socketSend, socketClose, getAttr, inHtml, leaf, blobKeep, blobDrop, importRule, importHash, animated, loadsFonts, addFont, dropFont, localFont, cNew, cDrop, cReset, cEmpty, cShow, cSave, cRestore, cMatrix, cPaint, cSet, cDash, cShadow, cFilter, cPath, cFill, cStroke, cClip, cRect, cHit, cDraw, cRead, cWrite, cSnap, cPicture, cNode, cDecode, cColor, cPng, cText, gl, glNames, glNew, glWork, glExtensions, glPicture, sound, media, trace, animatedAttr, expectedHash, like, looseNodes, dropNodes, nowLoose, marks, field, focus, loadScript, database, setDatabase, dropDatabase, disk,
    mediaTexts, containerText, mediaMatches, motion, motionStyle, animatedPseudo, place, pour, setText, putAttr, up, active, clone, size, custom, light, htmlShadow, write, openDoc, closeDoc, closest, tokens, script, frame, worker, stopDoc, endDoc, told, marked, topLayer, full, hitIn, textRects, scrollSize, frameShows, clip, setClip, site, openTab, tabShows, closeTab, all, got, gotHead, gotBytes, gotEnd, hold, letGo, due, showImage, referrer, headers, policed, forbidStyle, underPolicy, scriptLine, withHandlers, sheetWaits, nodesIn, hostOf, cleanRules, cleanParse, cleanPage, cleanOpen, cleanMore, cleanDrop, services, paintable, clearSite, pseudoStyle, pseudoRects, viewTransition, imageDensity, formOf, work, customName, madeCustom, doubled, moduleUrl, important, registerProperty, registration, containerMatches, inPx,
);

/// The parent of a document that is in a tab of its own.
pub(crate) const NO_PARENT: Node = Node::MAX;

/// How many nodes may gather before we ask which of them nobody needs.
const LOOSE: usize = 4000;

/// One stream that compresses or the other way.
enum Pack {
    In(comprimare::Deflate),
    Out(comprimare::Inflate),
    InBrotli(Box<brotli::Brotli>),
    OutBrotli(Box<brotli::Unbrotli>),
}

/// The engine's host: the page, plus the functions the prelude has registered.
pub struct Bridge<P: Pagina> {
    pub page: P,
    hooks: BTreeMap<String, u32>,
    /// Selectors already parsed (the last ones used).
    selectors: Vec<(String, Rc<List>)>,
    /// Which nodes made by the parser the prelude wants to hear about: 0 = frames and `on…` attributes, 1 = also
    /// possible custom elements, 2 = all.
    watch: u8,
    /// The parser has made a `<selectedcontent>`: the prelude wants to hear about options too.
    mirrors: bool,
    /// The `:target` element of each document.
    pub(crate) targets: BTreeMap<Node, Node>,
    /// Nodes that were made or taken out of their parent: perhaps nobody needs them any more (`unused.rs`).
    pub(crate) loose: Vec<Node>,
    /// When so many of them have gathered, it is time to look.
    loose_mark: usize,
    /// Frames and workers closed since the last look: each of them holds a whole world.
    closed: usize,
    /// The documents of the frames and workers closed (`nowLoose`) and not yet forgotten: `dead_groups` (part 373).
    pub(crate) dead_docs: Vec<Node>,
    pub(crate) loose_groups: Vec<Vec<Node>>,
    /// Shadow root or content of a template → its element; element → shadow root.
    pub(crate) hosts: BTreeMap<Node, Node>,
    pub(crate) shadows: BTreeMap<Node, Node>,
    /// The element that has the focus.
    focus: Rc<selectors::Focused>,
    /// What the scripts draw (`<canvas>`), and the canvases that are elements, by their node.
    drawings: Drawings,
    shown: BTreeMap<Node, u32>,
    sounds: Sounds,
    /// The readers of films that come in pieces (87-sursa-media.js), and the last number given.
    feeds: (BTreeMap<u32, crate::media::Feed>, u32),
    /// The VP8 decoders of `VideoDecoder` (87-decodor.js), by number.
    vp8: BTreeMap<u32, cyber_media::vp8_dec::Decoder>,
    /// The VP8 encoders of `VideoEncoder` (87-codor.js), by number.
    vp8_enc: BTreeMap<u32, cyber_media::vp8::Encoder>,
    /// The films and sounds we play ourselves (the page engine did not know their file), by element.
    own: BTreeMap<Node, crate::filme::Film>,
    /// The elements heard by a `MediaElementAudioSourceNode`: (context, node, cross-origin without CORS = silence).
    ears: BTreeMap<Node, (u32, u32, bool)>,
    /// The sound of a heard element that the page engine plays, decoded for the node.
    twins: BTreeMap<Node, crate::filme::Film>,
    /// Who hears the sound captured from an element now (`captureStream()`, part 334): (context, node, how loud), by element.
    /// The prelude tells the whole list each time it changes (87-media.js `capsAgain`).
    caps: BTreeMap<Node, Vec<(u32, u32, f32)>>,
    /// What the recorders that write the sound captured from an element have not taken yet (part 337): by element, then by
    /// recorder, (its rate, the left and the right channel).
    cap_taps: BTreeMap<Node, BTreeMap<u32, (f64, [Vec<f32>; 2])>>,
    /// The sound decoders of `AudioDecoder` (87-decodor-sunet.js), by number.
    audio_dec: BTreeMap<u32, crate::sunet_dec::Decoder>,
    /// The Opus encoders of `AudioEncoder` (87-codor-sunet.js), by number.
    audio_enc: BTreeMap<u32, crate::sunet_dec::Encoder>,
    /// `CompressionStream` and `DecompressionStream` at work, and the last number given.
    packs: (BTreeMap<u32, Pack>, u32),
    /// The cleaning rules used last (65-curat.js), by number, and the parsers of the HTML that comes in pieces.
    rules: (VecDeque<(u32, Rc<Rules>)>, u32),
    streams: (BTreeMap<u32, Parser>, u32),
    /// The import maps, by the global object of their window.
    pub(crate) maps: BTreeMap<u32, ImportMap>,
    /// The window the engine asks for now.
    map_of: u32,
    /// What the `blob:` addresses of the page hold.
    local: Local,
    /// What the prelude has given us to do (`loading.rs`).
    pub(crate) news: VecDeque<News>,
    /// Elements written as text with the attribute `customelementregistry`, though they do not have it.
    marked: Vec<Node>,
    /// Fields that belong to a form which is not around them, by the word of the parser: field → form.
    apart: BTreeMap<Node, Node>,
    /// Scripts the parser made from a tag with an attribute twice (`Pagina::parser_doubled`).
    doubled: BTreeSet<Node>,
    /// A document here has a Content Security Policy: the prelude looks at every style and nonce.
    policed: bool,
    pub(crate) work: Work,
}

/// How long the page keeps the user waiting (91-lungi.js): the task of now, and what has been spent on styles, on layout and on standing still.
#[derive(Default)]
pub(crate) struct Work {
    /// When the first script of this task began; `None` = none has.
    task: Option<f64>,
    /// A script called by the browser is at work: when it began.
    since: Option<f64>,
    held: Option<f64>,
    /// One of them took long: the prelude wants to hear when the task ends.
    long: bool,
    /// Something of the page has changed since the last frame.
    pub changed: bool,
    /// Milliseconds since the script began: styles, layout, waiting.
    spent: [f64; 3],
    /// Outside of scripts, since the last frame began: styles, layout.
    drawing: [f64; 3],
}

/// What a call of the page engine is counted as (`Work::spent`).
const STYLE: usize = 0;
const LAYOUT: usize = 1;
const PAUSE: usize = 2;

fn node(args: &[V], i: usize) -> Option<Node> {
    match args.get(i) {
        Some(V::Number(n)) if *n >= 0.0 && *n < u32::MAX as f64 => Some(*n as Node),
        _ => None,
    }
}

fn text(args: &[V], i: usize) -> &str {
    match args.get(i) {
        Some(V::String(s)) => s,
        _ => "",
    }
}

fn num(args: &[V], i: usize) -> f64 {
    match args.get(i) {
        Some(V::Number(n)) => *n,
        _ => 0.0,
    }
}

fn flag(args: &[V], i: usize) -> bool {
    matches!(args.get(i), Some(V::Bool(true)))
}

fn some(n: Option<Node>) -> V {
    n.map_or(V::Null, |n| V::Number(n as f64))
}

fn s(t: &str) -> V {
    V::String(t.to_string())
}

fn bytes(args: &[V], i: usize) -> &[u8] {
    match args.get(i) {
        Some(V::Bytes(b)) => b,
        _ => &[],
    }
}

/// The fonts of the computer (Local Font Access, 93-fonturi.js): [1] 0 = may pages list them, 1 = the list (four texts a
/// font), 2 = the file of the font named [2].
#[inline(never)]
fn local_fonts<P: Pagina>(p: &mut P, a: &[V]) -> V {
    match num(a, 1) as u8 {
        0 => V::Bool(p.has_local_fonts()),
        1 => V::List(p.local_fonts().into_iter().filter(|f| crate::fonturi::good_postscript(&f.postscript)).flat_map(|f| [V::String(f.postscript), V::String(f.full), V::String(f.family), V::String(f.style)]).collect()),
        _ => p.local_font_file(text(a, 2)).map_or(V::Null, V::Bytes),
    }
}

/// In the order the prelude expects (`HREF`, `ORIGIN` …).
/// The host's disk, for File System Access (93-disc.js): [0] says which question.
fn disk<P: Pagina>(p: &mut P, a: &[V]) -> V {
    match num(a, 0) as u8 {
        0 => V::Bool(p.has_disk()),
        1 => match p.pick_files(num(a, 1) as u8, flag(a, 2), text(a, 3), text(a, 4), text(a, 5)) {
            Some(l) => V::List(l.into_iter().map(V::String).collect()),
            None => V::Null,
        },
        2 => V::Number(p.disk_kind(text(a, 1)).min(2) as f64),
        3 => match p.disk_list(text(a, 1)) {
            Some(l) => V::List(l.into_iter().flat_map(|(n, d)| [V::String(n), V::Bool(d)]).collect()),
            None => V::Null,
        },
        4 => match p.disk_read(text(a, 1)) {
            Some((b, t)) => V::List(alloc::vec![V::Bytes(b), V::Number(t)]),
            None => V::Null,
        },
        5 => V::Bool(p.disk_write(text(a, 1), bytes(a, 2))),
        6 => V::Bool(p.disk_make(text(a, 1), flag(a, 2))),
        7 => V::Bool(p.disk_remove(text(a, 1), flag(a, 2))),
        8 => V::Bool(p.disk_rename(text(a, 1), text(a, 2))),
        9 => V::Bool(p.disk_allow(text(a, 1), flag(a, 2))),
        _ => V::Undefined,
    }
}

fn url_parts(u: &Url) -> V {
    let search = u.query.as_deref().filter(|q| !q.is_empty()).map_or_else(String::new, |q| format!("?{q}"));
    let hash = u.fragment.as_deref().filter(|f| !f.is_empty()).map_or_else(String::new, |f| format!("#{f}"));
    let port = u.port.map_or_else(String::new, |p| p.to_string());
    let parts = [u.href(), u.origin(), format!("{}:", u.scheme), u.username.clone(), u.password.clone(), u.host_text(), u.host.clone().unwrap_or_default(), port, u.path_text(), search, hash];
    V::List(parts.into_iter().map(V::String).collect())
}

/// (method, url, "name: value" lines, body, cookies), starting at argument `i`.
fn request(a: &[V], id: u32, i: usize) -> Request {
    let headers = text(a, i + 2).split('\n').filter_map(|l| l.split_once(": ")).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let body = match a.get(i + 3) {
        Some(V::Bytes(b)) => Some(b.clone()),
        _ => None,
    };
    Request { id, method: text(a, i).to_string(), url: text(a, i + 1).to_string(), headers, body, cookies: flag(a, i + 4), from: side(a, i + 5), cache: cache_mode(text(a, i + 6)), partition: text(a, i + 7).to_string() }
}

fn cache_mode(t: &str) -> CacheMode {
    match t {
        "no-store" => CacheMode::NoStore,
        "reload" => CacheMode::Reload,
        "no-cache" => CacheMode::NoCache,
        "force-cache" => CacheMode::ForceCache,
        "only-if-cached" => CacheMode::OnlyIfCached,
        _ => CacheMode::Default,
    }
}

/// Whose cookies may go (`cookieSide` in the prelude).
fn side(a: &[V], i: usize) -> From {
    match num(a, i) as u8 {
        1 => From::OtherSiteLink,
        2 => From::OtherSite,
        3 => From::OtherSiteForm,
        4 => From::Nobody,
        _ => From::SameSite,
    }
}

fn header_text(h: &[(String, String)]) -> String {
    h.iter().map(|(k, v)| format!("{k}: {}", v.replace(['\n', '\r'], " "))).collect::<Vec<_>>().join("\n")
}

/// Does a Content Security Policy have something to say about this element?
fn under_policy<P: Pagina>(p: &P, x: Node) -> bool {
    matches!(p.local_name(x), "style" | "base" | "video" | "audio" | "source" | "track") || (0..p.attr_count(x)).filter_map(|i| p.attr_at(x, i)).any(|a| a.ns.is_empty() && (matches!(a.local, "style" | "nonce") || a.local.starts_with("on")))
}

/// "" = null.
fn opt(t: &str) -> V {
    if t.is_empty() { V::Null } else { s(t) }
}

fn given(files: Vec<GivenFile>) -> V {
    V::List(files.into_iter().flat_map(|f| [V::String(f.name), V::String(f.path), V::String(f.content_type), V::Number(f.modified), V::Bytes(f.bytes)]).collect())
}
fn list(n: Vec<Node>) -> V {
    V::List(n.into_iter().map(|n| V::Number(n as f64)).collect())
}


// (Seldom asked: kept out of the way of the operations that every page does all the time.)
#[inline(never)]
fn media_texts(t: &str) -> V {
    V::List(crate::medii::texts(t).into_iter().map(V::String).collect())
}
/// The prelude of `@container` written back: [conditionText, [[name, query] …]], or null when the rule is wrong.
#[inline(never)]
fn container_text(t: &str) -> V {
    crate::containere::texts(t).map_or(V::Null, |(all, each)| {
        let l = each.into_iter().map(|(n, q)| V::List(alloc::vec![V::String(n), V::String(q)])).collect();
        V::List(alloc::vec![V::String(all), V::List(l)])
    })
}
/// What the user is asked for: the lists of the page engine, questions, paper.
#[inline(never)]
fn ask<P: Pagina>(p: &mut P, a: &[V]) -> V {
    match text(a, 0) {
        "picker" => {
            let Some(el) = node(a, 1) else { return V::Bool(false) };
            let many = flag(a, 3);
            let what = match text(a, 2) {
                "file" => Picker::Files { many, folder: flag(a, 4), accept: text(a, 5), camera: text(a, 6) },
                "select" => Picker::List { many },
                "color" => Picker::Color,
                kind => Picker::Moment(kind),
            };
            V::Bool(p.open_picker(el, what))
        }
        "pip?" => V::Bool(p.has_small_window()),
        "pip" => p.small_window(node(a, 1), num(a, 2), num(a, 3)).map_or(V::Null, |(w, h)| V::List(alloc::vec![V::Number(w), V::Number(h)])),
        "unnotify" => {
            p.take_notice(text(a, 1), text(a, 2), text(a, 3));
            V::Undefined
        }
        "badge" => {
            let n = num(a, 2);
            p.set_badge(text(a, 1), if n < 0.0 { None } else { Some(n as u64) });
            V::Undefined
        }
        "front" => {
            p.bring_forward(num(a, 1) as u32);
            V::Undefined
        }
        "privacy" => V::Bool(p.keep_private()),
        "askPermission" => V::Bool(p.ask_permission(text(a, 1), text(a, 2))),
        "password" => match text(a, 1) {
            "get" => p.password(text(a, 2), text(a, 3) != "silent").map_or(V::Null, |(id, word, name)| V::List([id, word, name].into_iter().map(V::String).collect())),
            "keep" => {
                p.keep_password(text(a, 2), text(a, 3), text(a, 4), text(a, 5));
                V::Undefined
            }
            _ => {
                p.ask_before_password(text(a, 2));
                V::Undefined
            }
        },
        "voices" => V::String(p.voices().iter().map(|v| format!("{}\t{}\t{}", v.uri, v.name, v.lang).replace('\n', " ")).collect::<Vec<_>>().join("\n").into()),
        "say" => V::Bool(p.say(num(a, 1) as u32, &Saying { text: text(a, 2), lang: text(a, 3), voice: text(a, 4), rate: num(a, 5), pitch: num(a, 6), volume: num(a, 7) })),
        "hush" => {
            p.hush(text(a, 1));
            V::Undefined
        }
        "focusLeaves" => V::Bool(p.focus_leaves(a.get(1) == Some(&V::Bool(true)))),
        "letter" => node(a, 1).and_then(|el| p.field_hit(el, num(a, 2), num(a, 3))).map_or(V::Null, |i| V::Number(i as f64)),
        "print" => {
            if let Some(d) = node(a, 1) {
                p.print(d);
            }
            V::Undefined
        }
        _ => {
            let kind = match text(a, 1) {
                "alert" => Question::Alert,
                "confirm" => Question::Confirm,
                _ => Question::Prompt(text(a, 4)),
            };
            p.ask_user(kind, text(a, 2), text(a, 3)).map_or(V::Null, V::String)
        }
    }
}
#[inline(never)]
fn media_matches<P: Pagina>(p: &P, a: &[V]) -> V {
    let word = |f: &str| if f == "display-mode" && text(a, 6) == "fullscreen" { Some("fullscreen".into()) } else { p.media_word(f) };
    V::Bool(crate::medii::matches(text(a, 0), &crate::medii::View { width: num(a, 1), height: num(a, 2), device: (num(a, 3), num(a, 4)), density: num(a, 5), paper: text(a, 7) == "print", word: &word }))
}
impl<P: Pagina + 'static> Bridge<P> {
    fn selector(&mut self, t: &str) -> Option<Rc<List>> {
        if let Some((_, l)) = self.selectors.iter().find(|x| x.0 == t) {
            return Some(l.clone());
        }
        let l = Rc::new(selectors::parse(t).ok()?);
        if self.selectors.len() >= 64 {
            self.selectors.remove(0);
        }
        self.selectors.push((t.to_string(), l.clone()));
        Some(l)
    }

    /// From inside which tree the selectors look: `:host`.
    fn seen_from(&self, n: Node, t: &str) -> Option<(Node, Node)> {
        if self.shadows.is_empty() || !t.contains(":host") {
            return None;
        }
        let mut root = n;
        while let Some(u) = self.page.parent(root) {
            root = u;
        }
        self.hosts.get(&root).filter(|h| self.shadows.get(h) == Some(&root)).map(|h| (root, *h))
    }

    fn target_of(&self, n: Node) -> Option<Node> {
        self.targets.get(&self.page.owner_document(n)).copied()
    }

    fn collect(&self, root: Node, mut keep: impl FnMut(&P, Node) -> bool) -> V {
        let mut out = Vec::new();
        let mut n = next_in_tree(&self.page, root, root);
        while let Some(x) = n {
            if self.page.kind(x) == Some(NodeKind::Element) && keep(&self.page, x) {
                out.push(x);
            }
            n = next_in_tree(&self.page, x, root);
        }
        list(out)
    }

    /// -1: `a` is before `b` in tree order, 1: after, 0: the same; None: different trees.
    fn order(&self, a: Node, b: Node) -> Option<i32> {
        let path = |mut n: Node| {
            let mut v = alloc::vec![n];
            while let Some(p) = self.page.parent(n) {
                v.push(p);
                n = p;
            }
            v.reverse();
            v
        };
        let (pa, pb) = (path(a), path(b));
        if pa[0] != pb[0] {
            return None;
        }
        let common = pa.iter().zip(&pb).take_while(|(x, y)| x == y).count();
        let (x, y) = match (pa.get(common), pb.get(common)) {
            (None, None) => return Some(0),
            (None, _) => return Some(-1),
            (_, None) => return Some(1),
            (Some(x), Some(y)) => (*x, *y),
        };
        // Both directions at once, so that the cost is the distance between them.
        let (mut f, mut g) = (self.page.next_sibling(x), self.page.prev_sibling(x));
        loop {
            if f == Some(y) {
                return Some(-1);
            }
            if g == Some(y) {
                return Some(1);
            }
            if f.is_none() && g.is_none() {
                return None;
            }
            f = f.and_then(|n| self.page.next_sibling(n));
            g = g.and_then(|n| self.page.prev_sibling(n));
        }
    }

    fn adopt(&mut self, root: Node, doc: Node) {
        let mut todo = alloc::vec![root];
        while let Some(r) = todo.pop() {
            let mut n = Some(r);
            while let Some(x) = n {
                self.page.set_owner_document(x, doc);
                if self.page.local_name(x) == "template" {
                    if let Some(c) = self.page.template_content(x) {
                        todo.push(c);
                    }
                }
                n = next_in_tree(&self.page, x, r);
            }
        }
    }

    /// Puts `c` into `parent` when that is a plain matter: an element, a text or a comment of the same document, in an
    /// element or a fragment. 0 = not that simple, nothing was done; 1 = done; 2 = done, and `c` is in a page and may
    /// hold something that starts there (a script, a frame, a shadow tree; with `custom`, also custom elements). Without `moves`, `c`
    /// must not have a parent.
    fn place(&mut self, parent: Node, c: Node, before: Option<Node>, moves: bool, custom: bool) -> u8 {
        let p = &mut self.page;
        let kind = p.kind(c);
        if !matches!(p.kind(parent), Some(NodeKind::Element | NodeKind::Fragment)) || !matches!(kind, Some(NodeKind::Element | NodeKind::Text | NodeKind::Comment)) {
            return 0;
        }
        if c == parent || Some(c) == before || before.is_some_and(|b| p.parent(b) != Some(parent)) || p.owner_document(c) != p.owner_document(parent) {
            return 0;
        }
        let deep = p.first_child(c).is_some() || p.local_name(c) == "template";
        let (shadows, policed, all) = (&self.shadows, self.policed, p.requests_all());
        let starts = |p: &P, x: Node| {
            let name = p.local_name(x);
            (!all && name == "style") || matches!(name, "selectedcontent" | "script" | "iframe" | "frame" | "details" | "dialog" | "link" | "meta" | "object" | "embed" | "image" | "video" | "audio" | "source" | "track" | "animate" | "set" | "animateTransform" | "animateMotion") || (name == "input" && attr(p, x, "type").is_some_and(|t| t.eq_ignore_ascii_case("image"))) || (policed && under_policy(p, x)) || (custom && name.contains('-')) || shadows.contains_key(&x)
        };
        let mut look = false;
        if kind == Some(NodeKind::Element) && (deep || starts(p, c)) {
            let mut root = parent;
            loop {
                if root == c {
                    return 0;
                }
                let Some(up) = p.parent(root) else { break };
                root = up;
            }
            if p.kind(root) == Some(NodeKind::Document) {
                look = custom || starts(p, c);
                let mut x = if look { None } else { next_in_tree(p, c, c) };
                while let Some(y) = x {
                    if starts(p, y) {
                        look = true;
                        break;
                    }
                    x = next_in_tree(p, y, c);
                }
            } else if deep && p.kind(root) == Some(NodeKind::Fragment) {
                // The content of a template, perhaps of one inside `c`.
                return 0;
            }
        }
        if let Some(old) = p.parent(c) {
            if !moves || p.local_name(old) == "style" {
                return 0;
            }
            self.part(c);
            self.page.remove(c);
        }
        self.page.insert(parent, c, before);
        1 + look as u8
    }

    /// See `Op::clone`. Without recursion: a page may be as deep as it likes.
    fn copy(&mut self, from: Node, doc: Node, special: &mut Vec<Node>) -> Node {
        let first = self.copy_one(from, doc, special);
        // (a node whose children are to be copied, its copy, the document of the copies)
        let mut todo = alloc::vec![(from, first, doc)];
        while let Some((x, y, doc)) = todo.pop() {
            let mut c = self.page.first_child(x);
            while let Some(k) = c {
                let made = self.copy_one(k, doc, special);
                self.page.insert(y, made, None);
                todo.push((k, made, doc));
                c = self.page.next_sibling(k);
            }
            if self.page.local_name(x) == "template" && self.page.kind(x) == Some(NodeKind::Element) {
                if let (Some(f), Some(t)) = (self.page.template_content(x), self.page.template_content(y)) {
                    self.hosts.insert(t, y);
                    let d = self.page.owner_document(t);
                    todo.push((f, t, d));
                }
            }
        }
        first
    }

    fn copy_one(&mut self, x: Node, doc: Node, special: &mut Vec<Node>) -> Node {
        let p = &mut self.page;
        let (name, data) = (p.local_name(x).to_string(), p.data(x).to_string());
        match p.kind(x) {
            Some(NodeKind::Element) => {
                let (ns, prefix) = (p.namespace(x).to_string(), p.prefix(x).to_string());
                let made = p.new_node(doc, NewNode::Element { ns: &ns, prefix: &prefix, local: &name });
                let mut more = matches!(name.as_str(), "input" | "textarea" | "script");
                for i in 0..p.attr_count(x) {
                    let Some(a) = p.attr_at(x, i) else { break };
                    more |= a.local.starts_with("on") || (self.policed && matches!(a.local, "style" | "nonce"));
                    let (ns, prefix, local, value) = (a.ns.to_string(), a.prefix.to_string(), a.local.to_string(), a.value.to_string());
                    p.set_attr(made, &ns, &prefix, &local, &value);
                }
                if more {
                    special.extend([x, made]);
                }
                made
            }
            Some(NodeKind::Text) => p.new_node(doc, NewNode::Text(&data)),
            Some(NodeKind::CData) => p.new_node(doc, NewNode::CData(&data)),
            Some(NodeKind::Comment) => p.new_node(doc, NewNode::Comment(&data)),
            Some(NodeKind::Pi) => p.new_node(doc, NewNode::Pi { target: &name, data: &data }),
            Some(NodeKind::Doctype) => {
                let (a, b) = p.doctype_ids(x);
                let (a, b) = (a.to_string(), b.to_string());
                p.new_node(doc, NewNode::Doctype { name: &name, public_id: &a, system_id: &b })
            }
            _ => p.new_node(doc, NewNode::Fragment),
        }
    }

    fn stopped(&mut self, stop: ParserStop) -> V {
        let mut out = alloc::vec![match stop {
            ParserStop::Script(s) => V::Number(s as f64),
            ParserStop::End | ParserStop::More => V::Null,
        }];
        out.extend(self.new_nodes().into_iter().map(|n| V::Number(n as f64)));
        V::List(out)
    }

    /// HTML read by our own parser, cleaned by rules (65-curat.js).
    #[inline(never)]
    fn cleaned(&mut self, op: Op, n: Node, a: &[V]) -> V {
        let rules = |s: &Self, i: usize| s.rules.0.iter().find(|r| r.0 == num(a, i) as u32).map(|r| r.1.clone());
        match op {
            // A number: are these rules still here? A text: new ones; their number.
            Op::cleanRules => {
                if let Some(V::String(t)) = a.first() {
                    self.rules.1 += 1;
                    self.rules.0.push_back((self.rules.1, Rc::new(Rules::read(t.split('\0')))));
                    if self.rules.0.len() > 64 {
                        self.rules.0.pop_front();
                    }
                    return V::Number(self.rules.1 as f64);
                }
                V::Bool(rules(self, 0).is_some())
            }
            // (context, text, rules, without scripts) → [a fragment, templates that stay templates, scripts that never run]
            Op::cleanParse => {
                let doc = self.page.owner_document(n);
                let root = self.page.new_node(doc, NewNode::Fragment);
                let mut p = html::fragment(&self.page, text(a, 1), n, root).cleaned(rules(self, 2));
                if flag(a, 3) {
                    p = p.without_scripts();
                }
                while let ParserStop::Script(_) = p.run(&mut self.page) {}
                self.loose.extend(p.left_out());
                self.loose.push(root);
                let (plain, dead) = p.special();
                V::List(alloc::vec![V::Number(root as f64), list(plain), list(dead)])
            }
            // (an empty document, text, rules)
            Op::cleanPage => {
                let mut p = Parser::new(text(a, 1), n, None).without_scripts().cleaned(rules(self, 2));
                while let ParserStop::Script(_) = p.run(&mut self.page) {}
                V::Undefined
            }
            // (context, parent, the child before which it goes, rules, without scripts) → the number of a parser
            Op::cleanOpen => {
                let mut p = html::fragment(&self.page, "", n, node(a, 1).unwrap_or(n)).cleaned(rules(self, 3)).living(node(a, 2));
                if flag(a, 4) {
                    p = p.without_scripts();
                }
                p.feed("", false);
                self.streams.1 += 1;
                self.streams.0.insert(self.streams.1, p);
                V::Number(self.streams.1 as f64)
            }
            // (number, text, is it all) → [script to run, is the place gone, the element whose text goes on, templates that stay templates,
            // scripts that never run, new nodes, (text that grew, what it was)…]
            Op::cleanMore => {
                let last = flag(a, 2);
                let Some(p) = self.streams.0.get_mut(&n) else { return V::Null };
                p.feed(text(a, 1), last);
                let stop = p.run(&mut self.page);
                let (c, (plain, dead)) = (p.changes(), p.special());
                if last && !matches!(stop, ParserStop::Script(_)) {
                    if let Some(p) = self.streams.0.remove(&n) {
                        self.loose.extend(p.left_out());
                    }
                }
                let mut out = alloc::vec![match stop {
                    ParserStop::Script(s) => V::Number(s as f64),
                    _ => V::Null,
                }, V::Bool(c.lost), some(c.half), list(plain), list(dead), list(c.new)];
                out.extend(c.grown.into_iter().flat_map(|(n, t)| [V::Number(n as f64), V::String(t)]));
                V::List(out)
            }
            _ => {
                if let Some(p) = self.streams.0.remove(&n) {
                    self.loose.extend(p.left_out());
                }
                V::Undefined
            }
        }
    }

    /// Films and sounds (`87-media.js`): (what, element, …).
    /// ("new", format, open) → a number, or null; ("add", number, bytes), ("end", number) → [bytes, good, more]; ("drop", number).
    #[inline(never)]
    fn packed(&mut self, a: &[V]) -> V {
        let id = num(a, 1) as u32;
        let end = match text(a, 0) {
            "new" => {
                let open = flag(a, 2);
                let pack = match (text(a, 1), comprimare::Form::of(text(a, 1))) {
                    ("brotli", _) if open => Pack::OutBrotli(Box::default()),
                    ("brotli", _) => Pack::InBrotli(Box::new(brotli::Brotli::new())),
                    (_, Some(f)) if open => Pack::Out(comprimare::Inflate::new(f)),
                    (_, Some(f)) => Pack::In(comprimare::Deflate::new(f)),
                    _ => return V::Null,
                };
                self.packs.1 += 1;
                self.packs.0.insert(self.packs.1, pack);
                return V::Number(self.packs.1 as f64);
            }
            "drop" => {
                self.packs.0.remove(&id);
                return V::Null;
            }
            w => w == "end",
        };
        let (out, good, more) = match self.packs.0.get_mut(&id) {
            None => return V::Null,
            Some(Pack::In(d)) => (if end { d.end() } else { d.add(bytes(a, 2)) }, true, false),
            Some(Pack::InBrotli(d)) => (if end { d.end() } else { d.add(bytes(a, 2)) }, true, false),
            Some(Pack::Out(i)) if end => (Vec::new(), i.ended(), false),
            Some(Pack::OutBrotli(i)) if end => (Vec::new(), i.ended(), false),
            Some(Pack::OutBrotli(i)) => {
                let (out, good) = i.add(bytes(a, 2));
                (out, good, i.more)
            }
            Some(Pack::Out(i)) => {
                let (out, good) = i.add(bytes(a, 2));
                (out, good, i.more)
            }
        };
        if end || !good {
            self.packs.0.remove(&id);
        }
        V::List(alloc::vec![V::Bytes(out), V::Bool(good), V::Bool(more)])
    }
    #[inline(never)]
    fn media(&mut self, a: &[V]) -> V {
        match text(a, 0) {
            // (What the page engine does not play, we may: `filme.rs`.)
            "can" => V::Number(match self.page.can_play(text(a, 1)) {
                0 => crate::filme::can_play(text(a, 1)),
                n => n,
            } as f64),
            "open" => match (node(a, 1), a.get(3)) {
                (Some(el), Some(V::Bytes(b))) => {
                    self.drop_own(el);
                    match self.page.open_media(el, text(a, 2), b) {
                        Some(m) => V::List(alloc::vec![V::Number(m.duration), V::Number(m.width as f64), V::Number(m.height as f64), V::Bool(m.audio), V::Bool(m.video), V::Bool(false)]),
                        None => match crate::filme::Film::open(b) {
                            Some(f) => {
                                let l = alloc::vec![V::Number(f.duration), V::Number(f.width as f64), V::Number(f.height as f64), V::Bool(f.has_sound()), V::Bool(f.has_picture()), V::Bool(true)];
                                self.own.insert(el, f);
                                V::List(l)
                            }
                            None => V::Null,
                        },
                    }
                }
                _ => V::Null,
            },
            // Our own film [1] at [2] seconds: [the frame shown, its time, width, height], or null (no picture / broken before it).
            "own at" => {
                let Some(f) = node(a, 1).and_then(|el| self.own.get_mut(&el)) else { return V::Null };
                let Some(i) = f.frame_at(num(a, 2)) else { return V::Null };
                f.show(i);
                match f.shown {
                    Some(s) if f.size.0 > 0 => V::List(alloc::vec![V::Number(s as f64), V::Number(f.frame_time(s)), V::Number(f.size.0 as f64), V::Number(f.size.1 as f64)]),
                    _ => V::Null,
                }
            }
            // Its picture now, as a picture of the canvases → its number.
            "own picture" => {
                let Some(f) = node(a, 1).and_then(|el| self.own.get(&el)) else { return V::Null };
                let p = crate::desen::Picture { w: f.size.0, h: f.size.1, px: f.rgba.clone() };
                if f.rgba.len() != f.size.0 as usize * f.size.1 as usize || f.rgba.is_empty() {
                    return V::Null;
                }
                V::Number(self.drawings.keep(p) as f64)
            }
            // Its sound, from where it was given up to a little ahead (called often while it plays). It goes to the node that
            // hears the element, else (our own film) to the speakers; and, whole (without the element's volume), to those who
            // hear what is captured from it (`caps`).
            "own sound" => {
                let Some(el) = node(a, 1) else { return V::Null };
                let now = self.page.now_ms();
                let ear = self.ears.get(&el).copied();
                let caps = self.caps.get(&el).cloned().unwrap_or_default();
                let speakers = ear.is_none() && self.own.contains_key(&el);
                let taps = self.cap_taps.get(&el).is_some_and(|t| !t.is_empty());
                let contexts = &self.sounds.contexts;
                let rate = match (ear, caps.first()) {
                    // (Heard by a node: the sound goes there, at the rate of its context, and not to the speakers.)
                    (Some((c, _, _)), _) => contexts.get(&c).map(|x| x.rate),
                    (None, _) if speakers => Some(self.page.sound_rate()),
                    (None, Some(&(c, _, _))) => contexts.get(&c).map(|x| x.rate),
                    (None, None) if taps => Some(48_000.0),
                    (None, None) => None,
                };
                let Some(rate) = rate else { return V::Null };
                let f = match self.own.get_mut(&el) {
                    Some(f) => f,
                    None => match self.twins.get_mut(&el) {
                        Some(f) => f,
                        None => return V::Null,
                    },
                };
                let whole = !caps.is_empty() || taps;
                let Some((jumped, ch)) = f.sound_now(now, rate, if speakers { 0.2 } else { 0.1 }, whole) else { return V::Null };
                // (Given whole for the captures: the element's own way out gets it with its volume.)
                let scaled: Option<Vec<Vec<f32>>> = (whole && (ear.is_some() || speakers)).then(|| {
                    let g = f.volume();
                    ch.iter().map(|c| c.iter().map(|v| v * g).collect()).collect()
                });
                let heard: &[Vec<f32>] = scaled.as_deref().unwrap_or(&ch);
                if let Some((c, n, foreign)) = ear {
                    if let Some(x) = self.sounds.contexts.get_mut(&c) {
                        if jumped {
                            x.feed(n, rate, None);
                        }
                        if !foreign {
                            x.feed(n, rate, Some(heard));
                        }
                    }
                } else if speakers {
                    if jumped {
                        self.page.stop_sound(OWN_SOUND | el);
                    }
                    self.page.play_sound(OWN_SOUND | el, rate, heard);
                }
                for (c, n, g) in caps {
                    if let Some(x) = self.sounds.contexts.get_mut(&c) {
                        if jumped {
                            x.feed(n, rate, None);
                        }
                        if g == 1.0 {
                            x.feed(n, rate, Some(&ch));
                        } else {
                            let quieter: Vec<Vec<f32>> = ch.iter().map(|c| c.iter().map(|v| v * g).collect()).collect();
                            x.feed(n, rate, Some(&quieter));
                        }
                    }
                }
                for (r, [l, rt]) in self.cap_taps.get_mut(&el).into_iter().flat_map(|t| t.values_mut()) {
                    if *r != rate {
                        (*r, *l, *rt) = (rate, Vec::new(), Vec::new());
                    }
                    // (At most 10 s kept for a recorder that takes nothing.)
                    if l.len() < 480_000 {
                        let first = ch.first().map_or(&[][..], Vec::as_slice);
                        l.extend_from_slice(first);
                        rt.extend_from_slice(ch.get(1).map_or(first, Vec::as_slice));
                    }
                }
                V::Null
            }
            // Recorder [2] writes the sound captured from [1] ([3] = on), or no more.
            "cap tap" => {
                let Some(el) = node(a, 1) else { return V::Null };
                let t = self.cap_taps.entry(el).or_default();
                if flag(a, 3) {
                    t.entry(num(a, 2) as u32).or_insert((0.0, [Vec::new(), Vec::new()]));
                } else {
                    t.remove(&(num(a, 2) as u32));
                }
                V::Null
            }
            // What recorder [2] has not taken yet of the sound captured from [1]: [its rate, left, right], or null.
            "cap tapped" => {
                let Some((r, [l, rt])) = node(a, 1).and_then(|el| self.cap_taps.get_mut(&el)?.get_mut(&(num(a, 2) as u32))) else { return V::Null };
                if l.is_empty() {
                    return V::Null;
                }
                V::List(alloc::vec![V::Number(*r), float_bytes(&core::mem::take(l)), float_bytes(&core::mem::take(rt))])
            }
            // Who hears what is captured from [1] now, as (context, node, how loud) after it; those left out hear silence at once.
            "caps" => {
                let Some(el) = node(a, 1) else { return V::Null };
                let new: Vec<(u32, u32, f32)> = (2..a.len().saturating_sub(2)).step_by(3).map(|i| (num(a, i) as u32, num(a, i + 1) as u32, num(a, i + 2).clamp(0.0, 1.0) as f32)).collect();
                let old = if new.is_empty() { self.caps.remove(&el) } else { self.caps.insert(el, new.clone()) }.unwrap_or_default();
                for (c, n, _) in old.into_iter().filter(|p| !new.iter().any(|q| (q.0, q.1) == (p.0, p.1))) {
                    if let Some(x) = self.sounds.contexts.get_mut(&c) {
                        let r = x.rate;
                        x.feed(n, r, None);
                    }
                }
                V::Null
            }
            // A MediaElementAudioSourceNode hears [1]: [2] context, [3] node, [4] cross-origin (silence).
            "heard" => {
                let Some(el) = node(a, 1) else { return V::Null };
                self.ears.insert(el, (num(a, 2) as u32, num(a, 3) as u32, flag(a, 4)));
                if self.own.get(&el).is_some_and(|f| f.has_sound()) {
                    self.page.stop_sound(OWN_SOUND | el);
                }
                V::Null
            }
            // The file [2] of a heard element that the page engine plays: its sound, decoded here → whether there is one.
            "twin" => {
                let (Some(el), Some(V::Bytes(b))) = (node(a, 1), a.get(2)) else { return V::Bool(false) };
                let s = crate::sunet::own(b).or_else(|| self.page.decode_sound(b));
                match s.and_then(|s| crate::filme::Film::of_sound(s.ch, s.rate)) {
                    Some(f) => {
                        self.twins.insert(el, f);
                        V::Bool(true)
                    }
                    None => V::Bool(false),
                }
            }
            // One frame for the VP8 decoder number [1] (made when first asked): [width, height, Y U V, shown], or why not.
            "vp8 decode" => {
                let d = self.vp8.entry(num(a, 1) as u32).or_default();
                match d.decode(bytes(a, 2)) {
                    Ok(f) => {
                        let mut px = f.y;
                        px.extend(f.u);
                        px.extend(f.v);
                        V::List(alloc::vec![V::Number(f.width as f64), V::Number(f.height as f64), V::Bytes(px), V::Bool(f.show)])
                    }
                    Err(cyber_media::vp8_dec::Error::TooBig) => s("big"),
                    Err(_) => s("broken"),
                }
            }
            // The sound decoders: can we ([1] codec, [2] channels)? A new one ([1] number, codec, rate, channels, description)?
            "audio supported" => V::Bool(crate::sunet_dec::supported(text(a, 1), num(a, 2) as u32)),
            "audio new" => {
                let d = match a.get(5) {
                    Some(V::Bytes(b)) => Some(&b[..]),
                    _ => None,
                };
                match crate::sunet_dec::Decoder::new(text(a, 2), num(a, 3), num(a, 4) as u32, d) {
                    Some(dec) => {
                        self.audio_dec.insert(num(a, 1) as u32, dec);
                        V::Bool(true)
                    }
                    None => V::Bool(false),
                }
            }
            "audio skip" => V::Number(self.audio_dec.get_mut(&(num(a, 1) as u32)).map_or(0.0, |d| d.skip_start())),
            // A packet → [rate, channels, the samples one channel after another as f32], null (none yet), or "broken".
            "audio decode" => {
                let Some(d) = self.audio_dec.get_mut(&(num(a, 1) as u32)) else { return s("broken") };
                match d.packet(bytes(a, 2)) {
                    None => s("broken"),
                    Some(ch) if ch.first().is_none_or(Vec::is_empty) => V::Null,
                    // (Interleaved, as `f32`.)
                    Some(ch) => {
                        let n = ch[0].len();
                        let mut v = Vec::with_capacity(n * ch.len());
                        for i in 0..n {
                            v.extend(ch.iter().map(|c| c.get(i).copied().unwrap_or(0.0)));
                        }
                        V::List(alloc::vec![V::Number(d.rate), V::Number(ch.len() as f64), float_bytes(&v)])
                    }
                }
            }
            "audio flush" => {
                if let Some(d) = self.audio_dec.get_mut(&(num(a, 1) as u32)) {
                    d.flush();
                }
                V::Undefined
            }
            // The Opus encoders: a new one ([1] number, rate, channels, bits per second, frame size (120 << [5] samples),
            // frames per packet, DTX, VBR) →
            // its OpusHead, or null; samples ([2] the channels as f32, one after another) → the packets (null = left out);
            // the rest; dropped.
            "audio enc new" => {
                let (id, rate, ch) = (num(a, 1) as u32, num(a, 2), num(a, 3) as usize);
                match crate::sunet_dec::Encoder::new(rate, ch, num(a, 4).clamp(0.0, 1e9) as u32, num(a, 5).clamp(0.0, 9.0) as u8, num(a, 6) as usize, flag(a, 7), flag(a, 8)) {
                    Some(e) => {
                        let h = e.head();
                        self.audio_enc.insert(id, e);
                        V::Bytes(h)
                    }
                    None => V::Null,
                }
            }
            "audio enc" | "audio enc flush" => {
                let flush = text(a, 0) == "audio enc flush";
                let Some(e) = self.audio_enc.get_mut(&(num(a, 1) as u32)) else { return V::Null };
                let out = if flush {
                    e.flush()
                } else {
                    let all = floats(a.get(2).unwrap_or(&V::Null));
                    let c = e.channels;
                    if all.len() % c != 0 {
                        return V::Null;
                    }
                    let n = all.len() / c;
                    let ch: Vec<Vec<f32>> = (0..c).map(|k| all[k * n..(k + 1) * n].to_vec()).collect();
                    e.feed(&ch)
                };
                V::List(out.into_iter().map(|p| p.map_or(V::Null, V::Bytes)).collect())
            }
            "audio enc drop" => {
                self.audio_enc.remove(&(num(a, 1) as u32));
                V::Undefined
            }
            "audio drop" => {
                self.audio_dec.remove(&(num(a, 1) as u32));
                V::Undefined
            }
            "vp8 drop" => {
                self.vp8.remove(&(num(a, 1) as u32));
                V::Undefined
            }
            // A frame for the VP8 encoder number [1] (made when first asked, [2] x [3] of quality [4]): [5] = I420 (or RGBA
            // if [7]), a key frame if [6] → [the frame, is it a key frame], or null.
            "vp8 encode" => {
                let (id, w, h) = (num(a, 1) as u32, num(a, 2) as u32, num(a, 3) as u32);
                if self.vp8_enc.get(&id).is_none_or(|e| e.size() != (w, h)) {
                    let Some(e) = cyber_media::vp8::Encoder::new(w, h, num(a, 4) as f32) else { return V::Null };
                    self.vp8_enc.insert(id, e);
                }
                let Some(e) = self.vp8_enc.get_mut(&id) else { return V::Null };
                let px = bytes(a, 5);
                let done = if flag(a, 7) {
                    e.encode_rgba_frame(px, flag(a, 6))
                } else {
                    let (ys, cs) = (w as usize * h as usize, w.div_ceil(2) as usize * h.div_ceil(2) as usize);
                    match (px.get(..ys), px.get(ys..ys + cs), px.get(ys + cs..ys + 2 * cs)) {
                        (Some(y), Some(u), Some(v)) => e.encode_frame(y, u, v, flag(a, 6)),
                        _ => None,
                    }
                };
                match done {
                    Some((b, key)) => V::List(alloc::vec![V::Bytes(b), V::Bool(key)]),
                    None => V::Null,
                }
            }
            "vp8 encoder drop" => {
                self.vp8_enc.remove(&(num(a, 1) as u32));
                V::Undefined
            }
            // A recorder's file (MediaRecorder): the start of a WebM with one VP8 track of [1] x [2].
            // [1] x [2] = the picture (0 = no picture track), [3] = channels of the sound (0 = none); the picture is track 1.
            "webm" => {
                let mut t = Vec::new();
                if num(a, 1) > 0.0 {
                    t.push(cyber_media::webm::Track::Vp8 { w: num(a, 1) as u32, h: num(a, 2) as u32 });
                }
                if num(a, 3) > 0.0 {
                    t.push(cyber_media::webm::Track::Opus { channels: if num(a, 3) >= 2.0 { 2 } else { 1 }, input_rate: 48_000, pre_skip: cyber_media::opus::DELAY as u16 });
                }
                V::Bytes(cyber_media::webm::header(&t))
            }
            // Then a cluster: [1] = for each frame (time in ms, key frame, length, track) as f64 LE, [2] = the frames one after another.
            "webm cluster" => {
                let (idx, data) = (bytes(a, 1), bytes(a, 2));
                let mut blocks = Vec::new();
                let mut at = 0usize;
                for e in idx.chunks_exact(32) {
                    let f = |i: usize| f64::from_le_bytes(e[i * 8..i * 8 + 8].try_into().unwrap_or([0; 8]));
                    let len = f(2).max(0.0) as usize;
                    let Some(d) = data.get(at..at.saturating_add(len)) else { break };
                    at += len;
                    blocks.push(cyber_media::webm::Block { track: f(3).clamp(1.0, 2.0) as u8, time_ms: f(0).max(0.0) as u64, key: f(1) != 0.0, data: d });
                }
                V::Bytes(cyber_media::webm::clusters(&blocks, 5_000))
            }
            // A film in pieces: a new reader (its type) → its number, or null.
            "feed" => match crate::media::Feed::new(text(a, 1)) {
                Some(f) => {
                    self.feeds.1 += 1;
                    self.feeds.0.insert(self.feeds.1, f);
                    V::Number(self.feeds.1 as f64)
                }
                None => V::Null,
            },
            // More of it → [was it good, is something half here, what it held …].
            "piece" => {
                let (n, Some(V::Bytes(b))) = (num(a, 1) as u32, a.get(2)) else { return V::Null };
                let Some(f) = self.feeds.0.get_mut(&n) else { return V::Null };
                let (l, ok) = f.push(b);
                if ok {
                    self.page.feed_media(n, b, num(a, 3));
                }
                let mut out = alloc::vec![V::Bool(ok), V::Bool(f.inside()), V::Bool(f.counts())];
                out.extend(l.into_iter().map(|p| match p {
                    Piece::Init(d, l) => {
                        let track = |t: Track| V::List(alloc::vec![V::Number(t.id as f64), V::String((t.kind as char).to_string().as_str().into()), V::String(t.codec.as_str().into()), V::String(t.lang.as_str().into()), V::Number(t.width as f64), V::Number(t.height as f64)]);
                        V::List(alloc::vec![V::Number(d), V::List(l.into_iter().map(track).collect())])
                    }
                    Piece::Frames(id, l) => {
                        let b = l.iter().flat_map(|f| [f.pts, f.dts, f.dur, f.key as u8 as f64]).flat_map(f64::to_le_bytes).collect();
                        V::List(alloc::vec![V::Number(id as f64), V::Bytes(b)])
                    }
                }));
                V::List(out)
            }
            "piece off" => {
                if let Some(f) = self.feeds.0.get_mut(&(num(a, 1) as u32)) {
                    f.reset();
                }
                V::Null
            }
            "feed off" => {
                self.feeds.0.remove(&(num(a, 1) as u32));
                self.page.unfeed_media(num(a, 1) as u32, 0.0, f64::INFINITY);
                V::Null
            }
            "feed cut" => {
                self.page.unfeed_media(num(a, 1) as u32, num(a, 2), num(a, 3));
                V::Null
            }
            "feeds" => {
                if let Some(el) = node(a, 1) {
                    let l: Vec<u32> = (2..a.len()).map(|i| num(a, i) as u32).collect();
                    self.page.media_feeds(el, &l);
                }
                V::Null
            }
            what => {
                if let Some(el) = node(a, 1) {
                    let now = crate::media::Playing { playing: flag(a, 2), at: num(a, 3), rate: num(a, 4), volume: num(a, 5) };
                    let ear = self.ears.get(&el).copied();
                    if what != "now" {
                        self.drop_own(el);
                    } else if self.own.contains_key(&el) || self.twins.contains_key(&el) {
                        let t = self.page.now_ms();
                        let f = match self.own.get_mut(&el) {
                            Some(f) => Some(f),
                            None => self.twins.get_mut(&el),
                        };
                        if let Some(f) = f {
                            let jumped = f.told(Some(now.clone()), t) && f.has_sound();
                            // (At the end what was given still plays out; a pause or a jump stops it.)
                            let ended = !now.playing && now.at >= f.duration - 1e-6;
                            if jumped && !ended {
                                for &(c, n, _) in self.caps.get(&el).map_or(&[][..], Vec::as_slice) {
                                    if let Some(x) = self.sounds.contexts.get_mut(&c) {
                                        let r = x.rate;
                                        x.feed(n, r, None);
                                    }
                                }
                            }
                            match ear {
                                Some((c, n, _)) if jumped && !ended => {
                                    if let Some(x) = self.sounds.contexts.get_mut(&c) {
                                        let r = x.rate;
                                        x.feed(n, r, None);
                                    }
                                }
                                Some(_) => {}
                                None if jumped => self.page.stop_sound(OWN_SOUND | el),
                                None => {}
                            }
                        }
                    }
                    // (The sound of a heard element goes only to its node: the page engine plays it silent.)
                    let mut told = now.clone();
                    if ear.is_some() {
                        told.volume = 0.0;
                    }
                    self.page.media_state(el, (what == "now").then_some(&told));
                }
                V::Null
            }
        }
    }

    /// Our own film of an element is not used any more.
    fn drop_own(&mut self, el: Node) {
        if let Some(f) = self.own.remove(&el) {
            if f.has_sound() {
                self.page.stop_sound(OWN_SOUND | el);
            }
        }
        self.twins.remove(&el);
        let ear = self.ears.get(&el).map(|&(c, n, _)| (c, n));
        for (c, n) in ear.into_iter().chain(self.caps.get(&el).into_iter().flatten().map(|&(c, n, _)| (c, n))) {
            if let Some(x) = self.sounds.contexts.get_mut(&c) {
                let r = x.rate;
                x.feed(n, r, None);
            }
        }
    }

    /// The nodes put in by the parser since the last time that the prelude wants to hear about.
    pub(crate) fn new_nodes(&mut self) -> Vec<Node> {
        let mut new = self.page.parser_inserted();
        let (p, watch, all) = (&self.page, self.watch, self.page.requests_all());
        self.mirrors = self.mirrors || new.iter().any(|&n| p.local_name(n) == "selectedcontent");
        let mirrors = self.mirrors;
        if watch < 2 {
            // What comes after a policy written in the page itself has to be looked at too.
            let policed = self.policed || new.iter().any(|&n| p.local_name(n) == "meta" && attr(p, n, "http-equiv").is_some_and(|v| v.trim().eq_ignore_ascii_case("content-security-policy")));
            new.retain(|&n| {
                p.kind(n) == Some(NodeKind::Element)
                    && (matches!(p.local_name(n), "iframe" | "frame" | "animate" | "set" | "animateTransform" | "animateMotion")
                        // (Without `requests_all` the prelude reads what a `<style>` imports.)
                        || (!all && p.local_name(n) == "style")
                        || (mirrors && matches!(p.local_name(n), "option" | "selectedcontent"))
                        || (policed && (p.local_name(n) == "meta" || under_policy(p, n)))
                        || (all && matches!(p.local_name(n), "img" | "link" | "object" | "embed" | "video" | "audio" | "source" | "track" | "input" | "image"))
                        || (0..p.attr_count(n)).filter_map(|i| p.attr_at(n, i)).any(|a| a.local.starts_with("on") || a.local == "shadowrootmode" || a.local == "customelementregistry" || (a.local == "open" && matches!(p.local_name(n), "details" | "dialog")) || (watch == 1 && a.local == "is"))
                        || (watch == 1 && p.local_name(n).contains('-')))
            });
        }
        new
    }

    /// What the parsers have said about fields put outside of their form.
    fn learn_fields(&mut self) {
        self.apart.extend(self.page.parser_fields());
    }
    /// `n` goes out of its place: a form and a field that do not go together do not belong together any more.
    fn part(&mut self, n: Node) {
        self.learn_fields();
        if self.apart.is_empty() {
            return;
        }
        let p = &self.page;
        let inside = |mut x: Node| loop {
            if x == n {
                break true;
            }
            match p.parent(x) {
                Some(up) => x = up,
                None => break false,
            }
        };
        self.apart.retain(|field, form| inside(*field) == inside(*form));
    }

    fn empty(&mut self, n: Node) {
        while let Some(c) = self.page.first_child(n) {
            self.page.remove(c);
            self.loose.push(c);
        }
    }

    /// Counts the time of a call of the page engine.
    fn timed<R>(&mut self, what: usize, f: impl FnOnce(&mut P) -> R) -> R {
        let from = self.page.now_ms();
        let r = f(&mut self.page);
        let took = self.page.now_ms() - from;
        let w = &mut self.work;
        (if w.since.is_some() { &mut w.spent } else { &mut w.drawing })[what] += took;
        r
    }
    /// The page engine says how long its own work for the frame has taken.
    pub(crate) fn frame_took(&mut self, style: f64, layout: f64) {
        self.work.drawing[STYLE] += style;
        self.work.drawing[LAYOUT] += layout;
    }
    /// `work(0)`: a script called by the browser begins; `work(1)`: it has ended; both give the time. `work(2)`: it was long: [when the task
    /// began, styles, layout, waiting]. `work(3)`: a frame begins: the time. `work(4)`: a frame has been drawn: [styles, layout].
    fn at_work(&mut self, what: f64) -> V {
        // (Inside of another one, or of the promise jobs: it is part of that.)
        if what == 0.0 && self.work.since.is_some() {
            return V::Number(0.0);
        }
        let now = self.page.now_ms();
        let w = &mut self.work;
        match what as u8 {
            0 => {
                w.task.get_or_insert(now);
                w.since = Some(now);
                w.spent = [0.0; 3];
            }
            1 => w.since = None,
            2 => {
                w.long = true;
                let [a, b, c] = w.spent;
                return V::List([w.task.unwrap_or(now), a, b, c].into_iter().map(V::Number).collect());
            }
            3 => w.drawing = [0.0; 3],
            // (Only for the input that test pages ask for.)
            5 => w.held = w.since.take(),
            6 => w.since = w.held.take(),
            _ => {
                w.changed = false;
                let [a, b, _] = core::mem::take(&mut w.drawing);
                return V::List(alloc::vec![V::Number(a), V::Number(b)]);
            }
        }
        V::Number(now)
    }

    fn call(&mut self, op: Op, a: &[V]) -> Result<V, String> {
        // Most functions work on a node given first.
        let n = node(a, 0).unwrap_or(u32::MAX);
        let p = &mut self.page;
        Ok(match op {
            Op::kind => V::Number(p.kind(n).map_or(0, |k| k as u8) as f64),
            Op::parent => some(p.parent(n)),
            Op::first => some(p.first_child(n)),
            Op::last => some(p.last_child(n)),
            Op::next => some(p.next_sibling(n)),
            Op::prev => some(p.prev_sibling(n)),
            Op::owner => V::Number(p.owner_document(n) as f64),
            Op::name => V::List(alloc::vec![opt(p.namespace(n)), opt(p.prefix(n)), s(p.local_name(n))]),
            Op::data => s(p.data(n)),
            Op::setData => {
                self.work.changed = true;
                p.set_data(n, text(a, 1));
                V::Undefined
            }
            Op::ids => {
                let (x, y) = p.doctype_ids(n);
                V::List(alloc::vec![s(x), s(y)])
            }
            Op::create => {
                let (x, y, z) = (text(a, 2), text(a, 3), text(a, 4));
                let what = match num(a, 1) as u8 {
                    1 => NewNode::Element { ns: x, prefix: y, local: z },
                    3 => NewNode::Text(x),
                    4 => NewNode::CData(x),
                    7 => NewNode::Pi { target: x, data: y },
                    8 => NewNode::Comment(x),
                    10 => NewNode::Doctype { name: x, public_id: y, system_id: z },
                    _ => NewNode::Fragment,
                };
                let made = p.new_node(n, what);
                self.loose.push(made);
                V::Number(made as f64)
            }
            Op::newDoc => {
                let made = p.new_document(flag(a, 0));
                // (The empty page of a new window is as in old times.)
                if flag(a, 1) {
                    p.set_quirks(made, true);
                }
                self.loose.push(made);
                V::Number(made as f64)
            }
            Op::insert => {
                self.work.changed = true;
                if let Some(c) = node(a, 1) {
                    if p.parent(c).is_some() {
                        self.part(c);
                    }
                    self.page.insert(n, c, node(a, 2));
                }
                V::Undefined
            }
            // Gives back the old parent.
            Op::remove => {
                self.work.changed = true;
                let old = p.parent(n);
                self.part(n);
                self.page.remove(n);
                self.loose.push(n);
                some(old)
            }
            // The form to which the parser has tied a field (`a[1]`: from now on it is tied no more).
            Op::formOf => {
                self.learn_fields();
                let Some(form) = self.apart.get(&n).copied() else { return Ok(V::Null) };
                let top = |mut x: Node| {
                    while let Some(up) = self.page.parent(x) {
                        x = up;
                    }
                    x
                };
                if flag(a, 1) || top(n) != top(form) {
                    self.apart.remove(&n);
                    return Ok(V::Null);
                }
                V::Number(form as f64)
            }
            Op::place => V::Number(node(a, 1).map_or(0, |c| self.place(n, c, node(a, 2), flag(a, 3), flag(a, 4))) as f64),
            // Takes the children of `a[1]` away and puts there those of the fragment `a[0]` (null = none).
            Op::pour => {
                self.work.changed = true;
                let Some(to) = node(a, 1) else { return Ok(V::Bool(false)) };
                let from = node(a, 0);
                if from.is_some_and(|f| p.owner_document(f) != p.owner_document(to)) {
                    return Ok(V::Bool(false));
                }
                self.empty(to);
                while let Some(c) = from.and_then(|f| self.page.first_child(f)) {
                    self.page.remove(c);
                    self.page.insert(to, c, None);
                }
                V::Bool(true)
            }
            Op::setText => {
                self.work.changed = true;
                self.empty(n);
                let t = text(a, 1);
                if !t.is_empty() {
                    let doc = self.page.owner_document(n);
                    let made = self.page.new_node(doc, NewNode::Text(t));
                    self.page.insert(n, made, None);
                }
                V::Undefined
            }
            // setAttribute in the usual case: gives back the old value; false = take the general way.
            Op::putAttr => {
                self.work.changed = true;
                let (q, v) = (text(a, 1), text(a, 2));
                let bad = |b: u8| matches!(b, 0 | b'\t' | b'\n' | 12 | b'\r' | b' ' | b'/' | b'=' | b'>' | b'A'..=b'Z');
                if q.is_empty() || q.bytes().any(bad) {
                    return Ok(V::Bool(false));
                }
                let mut old = V::Null;
                for i in 0..p.attr_count(n) {
                    let Some(x) = p.attr_at(n, i) else { break };
                    let plain = x.prefix.is_empty() && x.ns.is_empty();
                    if plain && x.local == q {
                        old = s(x.value);
                        break;
                    }
                    if !plain && q.ends_with(x.local) {
                        return Ok(V::Bool(false));
                    }
                }
                p.set_attr(n, "", "", q, v);
                old
            }
            // The node and its ancestors.
            Op::up => {
                let mut out = alloc::vec![n];
                let mut x = n;
                while let Some(y) = p.parent(x) {
                    out.push(y);
                    x = y;
                }
                list(out)
            }
            // A copy of the node `n` with all that is in it, for the document `a[1]`: its number, then pairs (old, new) of the
            // elements that also have something outside the tree (fields, scripts, `on…` attributes).
            Op::clone => {
                let Some(doc) = node(a, 1) else { return Ok(V::List(Vec::new())) };
                let mut out = Vec::new();
                let made = self.copy(n, doc, &mut out);
                self.loose.push(made);
                out.insert(0, made);
                list(out)
            }
            // (document, text or null = go on, 1 = block, 2 = turn, 3 = rest): null = not supported, else [script or null, new nodes …].
            Op::write => {
                let what = match a.get(1) {
                    Some(V::String(t)) => Written::Text(t),
                    _ if num(a, 2) == 1.0 => Written::Block,
                    _ if num(a, 2) == 2.0 => Written::Turn,
                    _ if num(a, 2) == 3.0 => Written::Rest,
                    _ => Written::Go,
                };
                let Some(stop) = p.parser_write(n, what) else { return Ok(V::Null) };
                self.stopped(stop)
            }
            Op::customName => {
                p.parser_watch(n, text(a, 1));
                V::Undefined
            }
            // Did the tag of script `n` have an attribute twice?
            Op::doubled => {
                let new = p.parser_doubled();
                self.doubled.extend(new);
                V::Bool(self.doubled.contains(&n))
            }
            Op::madeCustom => {
                if let (Some(el), Some(instead)) = (node(a, 1), node(a, 2)) {
                    p.parser_made(n, el, instead);
                }
                V::Undefined
            }
            Op::openDoc => {
                p.open_document(n, "");
                p.set_quirks(n, false);
                V::Undefined
            }
            Op::closeDoc => {
                let stop = p.parser_resume(n);
                self.stopped(stop)
            }
            // Is `n` far from any shadow tree: not in one, and neither it nor one of its ancestors has one?
            Op::light => {
                let mut x = n;
                loop {
                    if self.shadows.contains_key(&x) {
                        return Ok(V::Bool(false));
                    }
                    match p.parent(x) {
                        Some(y) => x = y,
                        None => return Ok(V::Bool(!self.hosts.contains_key(&x))),
                    }
                }
            }
            // (node, outer, then for each shadow root to be written: its element, the root, the opening tag)
            Op::htmlShadow => {
                let shadows: Vec<(Node, Node, String)> = (2..a.len()).step_by(3).filter_map(|i| Some((node(a, i)?, node(a, i + 1)?, text(a, i + 2).to_string()))).collect();
                V::String(serialize::html_with(p, n, flag(a, 1), &shadows, &self.marked))
            }
            // How many nodes are below `n`.
            Op::size => {
                let (mut k, mut x) = (0u32, next_in_tree(p, n, n));
                while let Some(y) = x {
                    k += 1;
                    x = next_in_tree(p, y, n);
                }
                V::Number(k as f64)
            }
            // The elements from `n` down, shadow trees too, that may be custom ones: a `-` in the name, or `is`.
            Op::custom => {
                let mut out = Vec::new();
                let mut todo = alloc::vec![n];
                while let Some(x) = todo.pop() {
                    if p.kind(x) == Some(NodeKind::Element) && (p.local_name(x).contains('-') || attr(p, x, "is").is_some()) {
                        out.push(x);
                    }
                    let mut c = p.last_child(x);
                    while let Some(y) = c {
                        todo.push(y);
                        c = p.prev_sibling(y);
                    }
                    if let Some(r) = self.shadows.get(&x) {
                        let mut c = p.last_child(*r);
                        while let Some(y) = c {
                            todo.push(y);
                            c = p.prev_sibling(y);
                        }
                    }
                }
                list(out)
            }
            // The nearest element, from this node up, where a click does something by itself.
            Op::active => {
                let mut x = Some(n);
                while let Some(y) = x {
                    let does = match p.local_name(y) {
                        "a" | "area" => attr(p, y, "href").is_some(),
                        "button" | "input" | "label" | "summary" => true,
                        _ => false,
                    };
                    let link = p.local_name(y) == "a" && (p.namespace(y) == SVG_NS || p.namespace(y) == "http://www.w3.org/1998/Math/MathML" && does);
                    if link || does && p.kind(y) == Some(NodeKind::Element) && p.namespace(y) == HTML_NS {
                        break;
                    }
                    x = p.parent(y);
                }
                some(x)
            }
            Op::closest => {
                let Some(l) = self.selector(text(a, 1)) else { return Ok(V::Bool(false)) };
                let mut cx = Ctx::new(Some(n), self.target_of(n), &self.focus);
                cx.host = self.seen_from(n, text(a, 1));
                let mut x = Some(n);
                while let Some(y) = x.filter(|y| self.page.kind(*y) == Some(NodeKind::Element)) {
                    if l.matches(&self.page, y, &cx) {
                        return Ok(some(x));
                    }
                    x = self.page.parent(y);
                }
                V::Null
            }
            // The different words of a text.
            Op::tokens => {
                let mut out: Vec<&str> = Vec::new();
                for t in text(a, 0).split(is_ascii_ws) {
                    if !t.is_empty() && !out.contains(&t) {
                        out.push(t);
                    }
                }
                V::List(out.into_iter().map(s).collect())
            }
            Op::adopt => {
                if let Some(d) = node(a, 1) {
                    self.adopt(n, d);
                }
                V::Undefined
            }
            Op::attr => attr(p, n, text(a, 1)).map_or(V::Null, s),
            // getAttribute: the first attribute with this qualified name.
            Op::getAttr => {
                let q = text(a, 1);
                let html = p.namespace(n) == HTML_NS && p.is_html_document(p.owner_document(n));
                let same = |have: &str, q: &str| if html { have.len() == q.len() && have.bytes().zip(q.bytes()).all(|(x, y)| x == y.to_ascii_lowercase()) } else { have == q };
                for i in 0..p.attr_count(n) {
                    let Some(x) = p.attr_at(n, i) else { break };
                    let hit = if x.prefix.is_empty() {
                        same(x.local, q)
                    } else {
                        q.len() == x.prefix.len() + 1 + x.local.len()
                            && q.is_char_boundary(x.prefix.len())
                            && q.as_bytes().get(x.prefix.len()) == Some(&b':')
                            && same(x.prefix, &q[..x.prefix.len()])
                            && same(x.local, &q[x.prefix.len() + 1..])
                    };
                    if hit {
                        return Ok(s(x.value));
                    }
                }
                V::Null
            }
            Op::inHtml => V::Bool(p.is_html_document(p.owner_document(n))),
            // Without a parent and without children.
            Op::leaf => V::Bool(p.parent(n).is_none() && p.first_child(n).is_none()),
            Op::attrNs => {
                let (ns, local) = (text(a, 1), text(a, 2));
                (0..p.attr_count(n)).filter_map(|i| p.attr_at(n, i)).find(|x| x.ns == ns && x.local == local).map_or(V::Null, |x| s(x.value))
            }
            Op::attrs => {
                let mut out = Vec::new();
                for i in 0..p.attr_count(n) {
                    if let Some(x) = p.attr_at(n, i) {
                        out.extend([opt(x.ns), opt(x.prefix), s(x.local), s(x.value)]);
                    }
                }
                V::List(out)
            }
            // Gives back the old value.
            Op::setAttr => {
                self.work.changed = true;
                let (ns, local) = (text(a, 1), text(a, 3));
                let old = (0..p.attr_count(n)).filter_map(|i| p.attr_at(n, i)).find(|x| x.ns == ns && x.local == local).map_or(V::Null, |x| s(x.value));
                p.set_attr(n, ns, text(a, 2), local, text(a, 4));
                old
            }
            Op::removeAttr => {
                self.work.changed = true;
                p.remove_attr(n, text(a, 1), text(a, 2));
                V::Undefined
            }
            Op::query => {
                let Some(l) = self.selector(text(a, 1)) else { return Ok(V::Null) };
                let mut cx = Ctx::new(Some(n), self.target_of(n), &self.focus);
                cx.host = self.seen_from(n, text(a, 1));
                list(l.select(&self.page, n, &cx, flag(a, 2)))
            }
            Op::matches => {
                let Some(l) = self.selector(text(a, 1)) else { return Ok(V::Null) };
                let mut cx = Ctx::new(node(a, 2).or(Some(n)), self.target_of(n), &self.focus);
                cx.host = self.seen_from(n, text(a, 1));
                V::Bool(l.matches(&self.page, n, &cx))
            }
            Op::byTag => {
                // (root, qualified name): getElementsByTagName; (root, local, namespace or null for any, true): …NS.
                let q = text(a, 1);
                if flag(a, 3) {
                    let any_ns = matches!(a.get(2), Some(V::Null));
                    let ns = text(a, 2);
                    return Ok(self.collect(n, |p, x| (q == "*" || p.local_name(x) == q) && (any_ns || p.namespace(x) == ns)));
                }
                let html = flag(a, 4);
                let low = q.to_ascii_lowercase();
                self.collect(n, |p, x| {
                    if q == "*" {
                        return true;
                    }
                    let want = if html && p.namespace(x) == HTML_NS { low.as_str() } else { q };
                    let pre = p.prefix(x);
                    if pre.is_empty() { p.local_name(x) == want } else { want.strip_prefix(pre).and_then(|r| r.strip_prefix(':')) == Some(p.local_name(x)) }
                })
            }
            Op::byClass => {
                let want: Vec<&str> = text(a, 1).split(is_ascii_ws).filter(|t| !t.is_empty()).collect();
                if want.is_empty() {
                    return Ok(V::List(Vec::new()));
                }
                let quirks = p.is_quirks(p.owner_document(n));
                self.collect(n, |p, x| {
                    attr(p, x, "class").is_some_and(|c| want.iter().all(|w| c.split(is_ascii_ws).any(|t| t == *w || (quirks && t.eq_ignore_ascii_case(w)))))
                })
            }
            Op::byAttr => {
                let (k, v) = (text(a, 1), text(a, 2));
                let html_only = flag(a, 3);
                self.collect(n, |p, x| attr(p, x, k) == Some(v) && (!html_only || p.namespace(x) == HTML_NS))
            }
            // A node and all that is below it.
            Op::nodesIn => {
                let mut out = alloc::vec![n];
                let mut x = next_in_tree(p, n, n);
                while let Some(y) = x {
                    out.push(y);
                    x = next_in_tree(p, y, n);
                }
                list(out)
            }
            Op::elements => self.collect(n, |_, _| true),
            Op::contains => {
                let mut m = node(a, 1);
                while let Some(x) = m {
                    if x == n {
                        return Ok(V::Bool(true));
                    }
                    m = p.parent(x);
                }
                V::Bool(false)
            }
            Op::rootOf => {
                let mut x = n;
                while let Some(y) = p.parent(x) {
                    x = y;
                }
                V::Number(x as f64)
            }
            Op::order => match node(a, 1).and_then(|b| self.order(n, b)) {
                Some(o) => V::Number(o as f64),
                None => V::Null,
            },
            Op::text => {
                let mut out = String::new();
                let mut m = next_in_tree(p, n, n);
                while let Some(x) = m {
                    if matches!(p.kind(x), Some(NodeKind::Text | NodeKind::CData)) {
                        out.push_str(p.data(x));
                    }
                    m = next_in_tree(p, x, n);
                }
                V::String(out)
            }
            Op::content => {
                let c = p.template_content(n);
                if let Some(c) = c {
                    self.hosts.insert(c, n);
                }
                some(c)
            }
            Op::shadow => {
                let root = p.attach_shadow(n);
                if let Some(r) = root {
                    self.hosts.insert(r, n);
                    self.shadows.insert(n, r);
                }
                some(root)
            }
            Op::services => V::Bool(p.service_workers()),
            Op::hostOf => some(self.hosts.get(&n).copied()),
            Op::cleanRules | Op::cleanParse | Op::cleanPage | Op::cleanOpen | Op::cleanMore | Op::cleanDrop => self.cleaned(op, n, a),
            Op::parseFragment => {
                let made = p.parse_fragment(n, text(a, 1));
                self.loose.push(made);
                V::Number(made as f64)
            }
            Op::looseNodes => {
                let live: Vec<Node> = (0..a.len()).filter_map(|i| node(a, i)).collect();
                let (ids, groups) = self.look_for_unused(&live);
                V::List(alloc::vec![list(ids), list(groups)])
            }
            Op::cNode | Op::cDecode | Op::loadsFonts | Op::addFont | Op::dropFont | Op::localFont | Op::cText | Op::trace => self.from_engine(op, n, a),
            Op::animated => {
                p.set_animated_style(n, text(a, 1));
                V::Undefined
            }
            Op::animatedAttr => {
                let value = match a.get(2) {
                    Some(V::String(t)) => Some(t.as_str()),
                    _ => None,
                };
                p.set_animated_attribute(n, text(a, 1), value);
                V::Undefined
            }
            Op::cShow => {
                if let Some(el) = node(a, 1) {
                    self.shown.insert(el, n);
                }
                V::Undefined
            }
            Op::cNew | Op::cDrop | Op::cReset | Op::cEmpty | Op::cSave | Op::cRestore | Op::cMatrix | Op::cPaint | Op::cSet | Op::cDash | Op::cShadow | Op::cFilter | Op::cPath | Op::cFill | Op::cStroke | Op::cClip | Op::cRect | Op::cHit | Op::cDraw | Op::cRead
            | Op::cWrite | Op::cSnap | Op::cPicture | Op::cColor | Op::cPng => draw(&mut self.drawings, op, n, a),
            Op::sound => self.sound(n, a),
            Op::media => self.media(a),
            Op::gl | Op::glNames | Op::glNew | Op::glWork | Op::glExtensions | Op::glPicture => webgl(&mut self.drawings, op, n, a),
            Op::importRule => {
                let Some(&V::JsObject(window)) = a.first() else { return Ok(V::Undefined) };
                let address = match a.get(3) {
                    Some(V::String(u)) => Some(u.as_str()),
                    _ => None,
                };
                self.maps.entry(window).or_default().add(text(a, 1), text(a, 2), address);
                V::Undefined
            }
            Op::importHash => {
                let Some(&V::JsObject(window)) = a.first() else { return Ok(V::Undefined) };
                self.maps.entry(window).or_default().expect(text(a, 1), text(a, 2));
                V::Undefined
            }
            Op::expectedHash => {
                let Some(&V::JsObject(window)) = a.first() else { return Ok(V::String(String::new())) };
                V::String(self.expected(window, text(a, 1)).into())
            }
            Op::moduleUrl => {
                let Some(&V::JsObject(window)) = a.first() else { return Ok(V::Null) };
                self.maps.entry(window).or_default().resolve(text(a, 1), text(a, 2)).map_or(V::Null, V::String)
            }
            Op::like => crate::importmap::like_url(text(a, 0), text(a, 1)).map_or(V::Null, V::String),
            Op::nowLoose => {
                self.loose.push(n);
                self.closed += 1;
                if self.page.kind(n) == Some(NodeKind::Document) && !self.dead_docs.contains(&n) {
                    self.dead_docs.push(n);
                }
                V::Undefined
            }
            Op::dropNodes => {
                let dead: Vec<usize> = (0..a.len()).filter_map(|i| node(a, i)).map(|n| n as usize).collect();
                let left = self.drop_unused(&dead);
                let p = &self.page;
                self.apart.retain(|field, form| p.kind(*field).is_some() && p.kind(*form).is_some());
                self.doubled.retain(|n| p.kind(*n).is_some());
                V::Number(left as f64)
            }
            Op::parseDoc => match p.parse_document(n, text(a, 1)) {
                Ok(()) => V::Null,
                Err(e) => V::String(e),
            },
            // The children that are elements.
            Op::kids => {
                let mut out = Vec::new();
                let mut m = p.first_child(n);
                while let Some(x) = m {
                    if p.kind(x) == Some(NodeKind::Element) {
                        out.push(x);
                    }
                    m = p.next_sibling(x);
                }
                list(out)
            }
            Op::firstByAttr => {
                let (k, v) = (text(a, 1), text(a, 2));
                let mut m = next_in_tree(p, n, n);
                while let Some(x) = m {
                    if attr(p, x, k) == Some(v) && p.kind(x) == Some(NodeKind::Element) {
                        break;
                    }
                    m = next_in_tree(p, x, n);
                }
                some(m)
            }
            // HTML elements with this id or name.
            Op::named => {
                let k = text(a, 1);
                self.collect(n, |p, x| attr(p, x, "id") == Some(k) || (attr(p, x, "name") == Some(k) && p.namespace(x) == HTML_NS))
            }
            Op::children => {
                let mut out = Vec::new();
                let mut m = p.first_child(n);
                while let Some(x) = m {
                    out.push(x);
                    m = p.next_sibling(x);
                }
                list(out)
            }
            Op::childCount => {
                let (mut k, mut m) = (0u32, p.first_child(n));
                while let Some(x) = m {
                    k += 1;
                    m = p.next_sibling(x);
                }
                V::Number(k as f64)
            }
            Op::index => {
                let (mut k, mut m) = (0u32, p.prev_sibling(n));
                while let Some(x) = m {
                    k += 1;
                    m = p.prev_sibling(x);
                }
                V::Number(k as f64)
            }
            Op::log => {
                p.log(text(a, 0));
                V::Undefined
            }
            Op::now => V::Number(p.now_ms()),
            Op::work => self.at_work(num(a, 0)),
            Op::url => V::String(p.url()),
            // (address, base, encoding of the page: only for its query)
            Op::resolve => url::resolve(&encoding::address(text(a, 0), text(a, 1), text(a, 2)), text(a, 1)).map_or(V::Null, V::String),
            Op::on => {
                if let Some(V::JsObject(f)) = a.get(1) {
                    self.hooks.insert(text(a, 0).to_string(), *f);
                }
                V::Undefined
            }
            Op::isHtml => V::Bool(p.is_html_document(n)),
            Op::quirks => V::Bool(p.is_quirks(n)),
            Op::topLayer => {
                self.work.changed = true;
                let els: Vec<Node> = (1..a.len()).filter_map(|i| node(a, i)).collect();
                p.set_top_layer(n, &els);
                let mut top: Vec<Node> = self.focus.top.iter().copied().filter(|x| p.owner_document(*x) != n).collect();
                top.extend(&els);
                self.focus = Rc::new(selectors::Focused { top, ..(*self.focus).clone() });
                p.pointed(&self.focus);
                V::Undefined
            }
            Op::full => match text(a, 0) {
                "can" => V::Bool(p.can_fullscreen()),
                "cldr" => cldr(text(a, 1)),
                "selector" => selector_text(a),
                "show" => {
                    p.set_fullscreen(node(a, 1), !flag(a, 2));
                    V::Undefined
                }
                kind @ ("over" | "pressed") => {
                    let (l, f) = ((1..a.len()).filter_map(|i| node(a, i)).collect(), &self.focus);
                    let (over, pressed) = if kind == "over" { (l, f.pressed.clone()) } else { (f.over.clone(), l) };
                    self.focus = Rc::new(selectors::Focused { over, pressed, ..(**f).clone() });
                    p.pointed(&self.focus);
                    V::Undefined
                }
                "fonts" => local_fonts(p, a),
                "dropper" => match num(a, 1) as u8 {
                    0 => V::Bool(p.has_eyedropper()),
                    1 => V::Bool(p.open_eyedropper(num(a, 2) as u32)),
                    _ => {
                        p.close_eyedropper(num(a, 2) as u32);
                        V::Undefined
                    }
                },
                "permission" => s(match p.permission(text(a, 1), text(a, 2)) {
                    0 => "denied",
                    1 => "prompt",
                    _ => "granted",
                }),
                "place" => match p.place(flag(a, 1)) {
                    Whereabouts::Later => V::Undefined,
                    Whereabouts::Unknown => V::Null,
                    Whereabouts::At(x) => V::List([x.latitude, x.longitude, x.accuracy, x.altitude, x.altitude_accuracy, x.heading, x.speed, x.time].into_iter().map(V::Number).collect()),
                },
                "awake" => {
                    p.keep_awake(flag(a, 1));
                    V::Undefined
                }
                "ratio" => V::Number(p.pixel_ratio()),
                "touch" => V::Bool(p.has_touch()),
                "picker" | "ask" | "print" | "letter" | "voices" | "say" | "hush" | "focusLeaves" | "pip?" | "pip" | "unnotify" | "badge" | "front" | "password" | "privacy" | "askPermission" => self.timed(PAUSE, |p| ask(p, a)),
                "accounts" => V::Bool(p.accounts()),
                "askAccount" => {
                    let account = |i: usize| Account { name: text(a, i), email: text(a, i + 1), picture: text(a, i + 2), provider: text(a, i + 3), privacy: text(a, i + 4), terms: text(a, i + 5) };
                    let (site, around, context) = (text(a, 2), text(a, 3), text(a, 4));
                    p.ask_account(match text(a, 1) {
                        "choose" => AccountWindow::Choose { site, around, context, accounts: (5..a.len()).step_by(6).map(account).collect() },
                        "enter" => AccountWindow::LogIn { site, around, provider: text(a, 5) },
                        "again" => AccountWindow::Again { site, around, account: account(5) },
                        "failed" => AccountWindow::Failed { site, provider: text(a, 5), why: text(a, 6), more: text(a, 7) },
                        _ => AccountWindow::None,
                    });
                    V::Undefined
                }
                "passkeys" => V::Bool(p.passkeys()),
                "thirdparty" => V::Bool(p.third_party_cookies()),
                "passkeyList" => V::List(p.kept_passkeys().into_iter().map(V::String).collect()),
                "passkeyKeep" => {
                    let what = match a.get(2) {
                        Some(V::String(t)) => Some(t.as_str()),
                        _ => None,
                    };
                    p.keep_passkey(text(a, 1), what);
                    V::Undefined
                }
                "passkeyAsk" => {
                    let names: Vec<(&str, &str)> = (3..a.len()).step_by(2).map(|i| (text(a, i), text(a, i + 1))).collect();
                    p.ask_passkey(flag(a, 1), text(a, 2), &names).map_or(V::Null, |x| V::List(alloc::vec![V::Number(x.which as f64), V::Bool(x.verified)]))
                }
                "handles" => V::Bool(p.handles(flag(a, 1), text(a, 2), text(a, 3), text(a, 4))),
                "share" => V::Bool(p.share(text(a, 1), text(a, 2), text(a, 3), num(a, 4) as u32)),
                "highlights" => {
                    let (mut out, mut i) = (Vec::new(), 2);
                    while i + 4 < a.len() {
                        let n = num(a, i + 4) as usize;
                        let mut h = TextHighlight { name: text(a, i).into(), kind: text(a, i + 1).into(), priority: num(a, i + 2) as i32, ranges: Vec::new() };
                        i += 5;
                        for _ in 0..n {
                            if let (Some(x), Some(y)) = (node(a, i), node(a, i + 2)) {
                                h.ranges.push((x, num(a, i + 1) as u32, y, num(a, i + 3) as u32));
                            }
                            i += 4;
                        }
                        out.push(h);
                    }
                    p.set_highlights(node(a, 1).unwrap_or(0), &out);
                    V::Undefined
                }
                "notify" => V::Bool(p.notify(text(a, 1), text(a, 2), text(a, 3), text(a, 4), text(a, 5))),
                _ => V::Bool(p.catch_mouse(flag(a, 1), flag(a, 2))),
            },
            Op::marked => {
                self.marked = (0..a.len()).filter_map(|i| node(a, i)).collect();
                self.marked.sort_unstable();
                V::Undefined
            }
            Op::html => V::String(serialize::html_with(p, n, flag(a, 1), &[], &self.marked)),
            Op::xml => serialize::xml(p, n, flag(a, 1), &self.marked).map_or(V::Null, V::String),
            Op::validName => V::Bool(crate::xml::is_name(text(a, 0))),
            // The attributes written in a processing instruction: [name, value, …].
            Op::pseudoAttrs => V::List(html::pseudo_attributes(text(a, 0)).unwrap_or_default().into_iter().flat_map(|(k, v)| [V::String(k), V::String(v)]).collect()),
            Op::rects => V::List(self.timed(LAYOUT, |p| p.rects(n)).into_iter().flat_map(|r| [r.x, r.y, r.w, r.h]).map(V::Number).collect()),
            Op::urlParse => {
                let base = match a.get(1) {
                    Some(V::String(b)) => match Url::parse(b, None) {
                        None => return Ok(V::Null),
                        b => b,
                    },
                    _ => None,
                };
                // (The third argument, when it is there: the encoding of the page.)
                let address = encoding::address(text(a, 0), text(a, 1), text(a, 2));
                Url::parse(&address, base.as_ref()).map_or(V::Null, |u| url_parts(&u))
            }
            Op::urlSet => {
                use url::Part::*;
                let Some(mut u) = Url::parse(text(a, 0), None) else { return Ok(V::Null) };
                let parts = [Protocol, Username, Password, Host, Hostname, Port, Pathname, Search, Hash];
                if let Some(p) = (num(a, 1) as usize).checked_sub(2).and_then(|i| parts.get(i)) {
                    u.set(*p, text(a, 2));
                }
                url_parts(&u)
            }
            Op::all => V::Bool(p.requests_all()),
            Op::referrer => V::String(p.referrer()),
            Op::began => p.navigation_began().map_or(V::Null, V::Number),
            Op::pageEncoding => V::String(p.encoding()),
            Op::headers => V::String(header_text(&p.page_headers())),
            // (number, ok, final address, media type, charset, bytes, encoding when nobody says it) → the encoding
            Op::got => {
                let mut name = "UTF-8";
                let file = flag(a, 1).then(|| {
                    let (body, n) = encoding::file_text(bytes(a, 5), text(a, 4), text(a, 3).ends_with("html"), text(a, 6));
                    name = n;
                    Resource { url: text(a, 2).into(), content_type: text(a, 3).into(), body }
                });
                self.news.push_back(News::Got { id: num(a, 0) as u32, file });
                s(name)
            }
            // The page of a frame, as it comes: (number, final address, charset, encoding when nobody says it), the bytes, the end
            Op::gotHead => {
                self.news.push_back(News::Head { id: num(a, 0) as u32, url: text(a, 1).into(), charset: text(a, 2).into(), or: text(a, 3).into() });
                V::Undefined
            }
            Op::gotBytes => {
                self.news.push_back(News::Bytes { id: num(a, 0) as u32, bytes: bytes(a, 1).to_vec() });
                V::Undefined
            }
            Op::gotEnd => {
                self.news.push_back(News::Done(num(a, 0) as u32));
                V::Undefined
            }
            Op::due => {
                self.news.push_back(News::Due(n));
                V::Undefined
            }
            Op::hold => {
                self.news.push_back(News::Hold(n));
                V::Undefined
            }
            Op::sheetWaits => {
                self.news.push_back(News::Sheet(n, flag(a, 1)));
                V::Undefined
            }
            Op::letGo => {
                self.news.push_back(News::LetGo(n));
                V::Undefined
            }
            Op::imageDensity => {
                p.image_density(n, num(a, 1));
                V::Undefined
            }
            Op::showImage => p.show_image(n, text(a, 1), text(a, 2), bytes(a, 3)).map_or(V::Null, |(w, h)| V::List(alloc::vec![V::Number(w), V::Number(h)])),
            Op::openTab => V::Bool(p.open_tab(num(a, 0) as u32, flag(a, 1))),
            Op::tabShows => {
                if let Some(doc) = node(a, 1) {
                    p.tab_shows(num(a, 0) as u32, doc);
                }
                V::Undefined
            }
            Op::closeTab => {
                p.close_tab(num(a, 0) as u32);
                V::Undefined
            }
            Op::site => s(crate::cookies::site(text(a, 0))),
            Op::utf8 => V::Bytes(text(a, 0).as_bytes().to_vec()),
            Op::decode => encoding::decode(text(a, 0), bytes(a, 1), flag(a, 2)).map_or(V::Null, V::String),
            // (encoding, bytes, fatal, is it the end?, state) → [text, bytes read, state], null = wrong bytes
            Op::decodePart => {
                let (mut mode, mut out) = (num(a, 4) as u32, String::new());
                match encoding::decode_part(text(a, 0), bytes(a, 1), flag(a, 2), flag(a, 3), &mut mode, &mut out) {
                    Some(n) => V::List(alloc::vec![V::String(out), V::Number(n as f64), V::Number(mode as f64)]),
                    None => V::Null,
                }
            }
            Op::encodeText => V::Bytes(encoding::encode_html(text(a, 0), text(a, 1))),
            Op::encoding => encoding::name(text(a, 0)).map_or(V::Null, s),
            Op::percentDecode => V::String(String::from_utf8_lossy(&url::percent_decode(text(a, 0))).into_owned()),
            Op::percentBytes => V::Bytes(url::percent_decode(text(a, 0))),
            Op::hash => V::Bytes(sha2::hash(num(a, 0) as u32, bytes(a, 1))),
            Op::pack => return Ok(self.packed(a)),
            Op::crypto => {
                let (mut n, mut b): (Vec<f64>, Vec<&[u8]>) = (Vec::new(), Vec::new());
                for v in a.iter().skip(1) {
                    match v {
                        V::Number(x) => n.push(*x),
                        V::Bytes(x) => b.push(x),
                        _ => {}
                    }
                }
                match cripto::work(text(a, 0), &n, &b, &mut || p.random_u64()) {
                    cripto::Answer::Bytes(x) => V::Bytes(x),
                    cripto::Answer::Many(x) => V::List(x.into_iter().map(V::Bytes).collect()),
                    cripto::Answer::Is(x) => V::Bool(x),
                    cripto::Answer::No => V::Null,
                }
            }
            Op::request => {
                p.request(request(a, num(a, 0) as u32, 1));
                V::Undefined
            }
            Op::stored => V::List(p.storage(flag(a, 0), text(a, 1)).into_iter().flat_map(|(k, v)| [V::String(k), V::String(v)]).collect()),
            Op::store => {
                let some = |i| match a.get(i) {
                    Some(V::String(t)) => Some(t.as_str()),
                    _ => None,
                };
                p.set_storage(flag(a, 0), text(a, 1), some(2), some(3));
                V::Undefined
            }
            Op::database => match p.database(text(a, 0), text(a, 1)) {
                Some(l) => V::List(l.into_iter().flat_map(|(k, v)| [V::String(k), V::Bytes(v)]).collect()),
                None => V::Null,
            },
            Op::setDatabase => {
                let value = match a.get(2) {
                    Some(V::Bytes(b)) => Some(b.as_slice()),
                    _ => None,
                };
                p.set_database(text(a, 0), text(a, 1), value);
                V::Undefined
            }
            Op::disk => disk(p, a),
            Op::dropDatabase => {
                p.drop_database(text(a, 0), text(a, 1));
                V::Undefined
            }
            Op::cookies => V::String(p.cookies_from(text(a, 0), side(a, 1))),
            Op::setCookie => {
                p.set_cookie_from(text(a, 0), text(a, 1), side(a, 2));
                V::Undefined
            }
            Op::navigate => {
                // (url, method, body, type, replace, new window, by the user, download name)
                let string = |i| match a.get(i) {
                    Some(V::String(t)) => Some(t.clone()),
                    _ => None,
                };
                p.navigate(Navigation {
                    url: text(a, 0).into(),
                    method: text(a, 1).into(),
                    body: match a.get(2) {
                        Some(V::Bytes(b)) => Some(b.clone()),
                        _ => None,
                    },
                    content_type: text(a, 3).into(),
                    replace: flag(a, 4),
                    new_window: flag(a, 5),
                    by_user: flag(a, 6),
                    behind: flag(a, 10),
                    download: string(7),
                    referrer: text(a, 8).into(),
                    from: side(a, 9),
                    headers: text(a, 11).lines().filter_map(|l| l.split_once(": ")).map(|(k, v)| (k.into(), v.into())).collect(),
                });
                V::Undefined
            }
            Op::historyChanged => {
                let url = text(a, 1).to_string();
                p.history_changed(match num(a, 0) as i32 {
                    0 => HistoryChange::Push(url),
                    1 => HistoryChange::Replace(url),
                    _ => HistoryChange::Go(num(a, 2) as i32, url),
                });
                V::Undefined
            }
            Op::historyGo => {
                p.history_go(num(a, 0) as i32);
                V::Undefined
            }
            Op::script => {
                let how = match text(a, 1) {
                    "block" => How::Block,
                    "defer" => How::Defer,
                    "order" => How::Order,
                    _ => How::Async,
                };
                let Some(&V::JsObject(window)) = a.get(3) else { return Ok(V::Undefined) };
                let doc = node(a, 2).unwrap_or(0);
                self.news.push_back(News::Script { el: n, how, doc, window, module: flag(a, 4), external: flag(a, 5), url: text(a, 6).into(), text: text(a, 7).into(), integrity: text(a, 8).into() });
                V::Undefined
            }
            // (The first argument is not a node here.)
            Op::frame => {
                let body = matches!(a.get(2), Some(V::String(_))).then(|| text(a, 2).to_string());
                self.news.push_back(News::Frame { token: num(a, 0) as u32, url: text(a, 1).into(), text: body, parent: node(a, 3).unwrap_or(NO_PARENT) });
                V::Undefined
            }
            Op::worker => {
                self.news.push_back(News::Worker);
                V::Undefined
            }
            Op::stopDoc => {
                let window = a.get(1).and_then(|w| if let V::JsObject(w) = w { Some(*w) } else { None });
                self.news.push_back(News::Stop { doc: n, window });
                V::Undefined
            }
            Op::told => {
                self.news.push_back(News::Told);
                V::Undefined
            }
            Op::endDoc => {
                self.news.push_back(News::End(n));
                V::Undefined
            }
            Op::socketOpen => {
                p.socket_open_from(num(a, 0) as u32, text(a, 1), text(a, 2), text(a, 3), side(a, 4));
                V::Undefined
            }
            Op::socketSend => {
                p.socket_send(num(a, 0) as u32, bytes(a, 1), flag(a, 2));
                V::Undefined
            }
            Op::socketClose => {
                p.socket_close(num(a, 0) as u32, num(a, 1) as u16, text(a, 2));
                V::Undefined
            }
            Op::sheet => {
                p.set_style_sheet(n, text(a, 1));
                V::Undefined
            }
            Op::sheetText => p.style_sheet(n).map_or(V::Null, V::String),
            Op::image => {
                p.load_image(n, text(a, 1));
                V::Undefined
            }
            Op::random => {
                let n = (num(a, 0) as usize).min(65_536);
                let mut out = Vec::with_capacity(n + 8);
                while out.len() < n {
                    out.extend(p.random_u64().to_le_bytes());
                }
                out.truncate(n);
                V::Bytes(out)
            }
            Op::historyOthers => V::Number(p.history_others() as f64),
            Op::cancel => {
                p.cancel_request(num(a, 0) as u32);
                V::Undefined
            }
            Op::requestNow => {
                match self.timed(PAUSE, |p| p.request_now(request(a, 0, 0))) {
                    Some(r) => V::List(alloc::vec![V::Number(r.status as f64), V::String(r.status_text), V::String(header_text(&r.headers)), V::Bytes(r.body)]),
                    None => V::Null,
                }
            }
            Op::byTags => {
                let names: Vec<&str> = text(a, 1).split(' ').collect();
                self.collect(n, |p, x| names.contains(&p.local_name(x)))
            }
            Op::policed => {
                self.policed = true;
                V::Undefined
            }
            // The elements of a tree (its root too) that a policy has to see: styles, nonces, `on…` attributes.
            Op::clearSite => {
                p.clear_site(text(a, 0), flag(a, 1), flag(a, 2).then(|| text(a, 3)));
                V::Undefined
            }
            // What of a document may be something to see: node, what it is, node, … (`false`) 1 = a text with letters, 2 = a picture, 3 = a
            // film, 4 = a canvas, 5 = a drawing (SVG), 8 = a field; (`true`) by their styles: 6 = a picture, 7 = a colour or a border.
            Op::paintable => {
                let styles = flag(a, 1);
                let p = &mut self.page;
                let (mut out, mut asked) = (Vec::new(), 0);
                let mut x = next_in_tree(p, n, n);
                while let Some(y) = x {
                    x = next_in_tree(p, y, n);
                    match p.kind(y) {
                        Some(NodeKind::Text) if !styles => {
                            if p.data(y).chars().any(|c| !c.is_whitespace()) {
                                out.extend([y, 1]);
                            }
                        }
                        Some(NodeKind::Element) => {
                            let what = match p.local_name(y) {
                                "input" | "textarea" if !attr(p, y, "type").is_some_and(|t| ["image", "hidden", "checkbox", "radio", "range", "color", "file"].iter().any(|x| t.eq_ignore_ascii_case(x))) => {
                                    x = next_skipping(p, y, n);
                                    8
                                }
                                "head" | "script" | "style" | "template" | "noscript" | "title" | "textarea" | "select" | "datalist" | "iframe" | "object" => {
                                    x = next_skipping(p, y, n);
                                    0
                                }
                                "img" | "image" => 2,
                                "input" if attr(p, y, "type").is_some_and(|t| t.eq_ignore_ascii_case("image")) => 2,
                                "video" => 3,
                                "canvas" => 4,
                                "svg" if p.first_child(y).is_some() => 5,
                                _ => 0,
                            };
                            if !styles {
                                if what != 0 {
                                    out.extend([y, what]);
                                }
                                continue;
                            }
                            asked += 1;
                            if asked > 2000 {
                                break;
                            }
                            let mut says = |name: &str| p.computed_style(y, name).unwrap_or_default().to_ascii_lowercase();
                            let picture = |v: &str| v.contains("url(") || v.contains("image-set(");
                            let back = says("background-image");
                            if picture(&back) || picture(&says("border-image-source")) || picture(&says("content")) || picture(&says("list-style-image")) {
                                out.extend([y, 6]);
                            } else if back.contains("gradient(") || !matches!(says("background-color").replace(' ', "").as_str(), "" | "transparent" | "rgba(0,0,0,0)") || matches!(says("border-top-style").as_str(), "solid" | "dashed" | "dotted" | "double" | "groove" | "ridge" | "inset" | "outset") {
                                out.extend([y, 7]);
                            }
                        }
                        _ => {}
                    }
                }
                list(out)
            }
            Op::underPolicy => {
                let V::List(mut l) = self.collect(n, |p, x| p.local_name(x) == "meta" || under_policy(p, x)) else { return Ok(V::Null) };
                let p = &self.page;
                if p.kind(n) == Some(NodeKind::Element) && (p.local_name(n) == "meta" || under_policy(p, n)) {
                    l.insert(0, V::Number(n as f64));
                }
                V::List(l)
            }
            // The elements with `on…` attributes, also in templates.
            Op::withHandlers => {
                let p = &mut self.page;
                let (mut todo, mut out) = (alloc::vec![n], Vec::new());
                while let Some(root) = todo.pop() {
                    let mut x = next_in_tree(p, root, root);
                    while let Some(y) = x {
                        if p.kind(y) == Some(NodeKind::Element) {
                            if (0..p.attr_count(y)).filter_map(|i| p.attr_at(y, i)).any(|a| a.ns.is_empty() && a.local.starts_with("on")) {
                                out.push(y);
                            }
                            if p.local_name(y) == "template" {
                                todo.extend(p.template_content(y));
                            }
                        }
                        x = next_in_tree(p, y, root);
                    }
                }
                list(out)
            }
            Op::scriptLine => V::String(format!("{} {}", p.script_line(n), p.script_column(n)).into()),
            Op::forbidStyle => {
                p.forbid_style(n, flag(a, 1));
                V::Undefined
            }
            Op::watch => {
                self.watch = num(a, 0) as u8;
                V::Undefined
            }
            Op::target => {
                match node(a, 1) {
                    Some(t) => self.targets.insert(n, t),
                    None => self.targets.remove(&n),
                };
                self.focus = Rc::new(selectors::Focused { targets: self.targets.iter().map(|t| (*t.0, *t.1)).collect(), ..(*self.focus).clone() });
                p.pointed(&self.focus);
                V::Undefined
            }
            Op::clip => p.clipboard().map_or(V::Null, |l| V::List(l.into_iter().flat_map(|(t, b)| [V::String(t), V::Bytes(b)]).collect())),
            Op::setClip => {
                let parts = a.chunks(2).filter_map(|c| match c {
                    [V::String(t), V::Bytes(b)] => Some((t.clone(), b.clone())),
                    _ => None,
                });
                p.set_clipboard(parts.collect());
                V::Undefined
            }
            Op::hitIn => list(p.hit_test_in(n, num(a, 1), num(a, 2))),
            Op::textRects => V::List(self.timed(LAYOUT, |p| p.text_rects(n, num(a, 1) as usize, num(a, 2) as usize)).into_iter().flat_map(|r| [r.x, r.y, r.w, r.h]).map(V::Number).collect()),
            Op::scrollSize => self.timed(LAYOUT, |p| p.scroll_size(n)).map_or(V::Null, |(w, h)| V::List(alloc::vec![V::Number(w), V::Number(h)])),
            Op::frameShows => {
                if let Some(doc) = node(a, 1) {
                    p.frame_shows(n, doc);
                }
                V::Undefined
            }
            Op::hit => list(p.hit_test(num(a, 0), num(a, 1))),
            Op::mediaTexts => media_texts(text(a, 0)),
            Op::containerText => container_text(text(a, 0)),
            Op::inPx => match node(a, 0).and_then(|el| p.in_px(el, text(a, 1), flag(a, 2))) {
                Some(v) => V::String(v),
                None => V::Null,
            },
            Op::containerMatches => match node(a, 0).and_then(|el| p.container_matches(el, text(a, 1))) {
                Some(v) => V::Bool(v),
                None => V::Null,
            },
            Op::mediaMatches => media_matches(p, a),
            Op::style => self.timed(STYLE, |p| p.computed_style(n, text(a, 1))).map_or(V::Null, V::String),
            Op::motion => match p.css_motion(n) {
                None => V::Null,
                Some(m) if !m.changed => V::Bool(false),
                Some(m) => V::List(m.list.into_iter().flat_map(|x| [V::Number(f64::from(x.el)), V::String(x.pseudo), V::Bool(x.fresh), V::String(x.changed.join(" "))]).collect()),
            },
            Op::motionStyle => {
                let when = match num(a, 3) as u8 {
                    1 => Moment::Before,
                    2 => Moment::Starting,
                    3 => Moment::Said,
                    _ => Moment::Now,
                };
                p.motion_style(n, text(a, 1), text(a, 2), when).map_or(V::Null, V::String)
            }
            Op::animatedPseudo => {
                p.set_animated_pseudo(n, text(a, 1), text(a, 2));
                V::Undefined
            }
            Op::pseudoStyle => self.timed(STYLE, |p| p.pseudo_style(n, text(a, 1), text(a, 2))).map_or(V::Null, V::String),
            Op::important => V::Bool(self.timed(STYLE, |p| p.important(n, text(a, 1), text(a, 2)))),
            Op::registerProperty => {
                self.work.changed = true;
                let initial = matches!(a.get(4), Some(V::String(_))).then(|| text(a, 4));
                p.register_property(n, text(a, 1), text(a, 2), flag(a, 3), initial);
                V::Undefined
            }
            Op::registration => match p.registration(n, text(a, 1)) {
                Some((syntax, inherits, initial)) => V::String(format!("{syntax}\u{0}{}{}", if inherits { "1" } else { "0" }, initial.map(|i| format!("\u{0}{i}")).unwrap_or_default()).into()),
                None => V::Null,
            },
            Op::viewTransition => {
                self.work.changed = true;
                p.set_view_transition(n, text(a, 1), text(a, 2));
                V::Undefined
            }
            Op::pseudoRects => V::List(p.pseudo_rects(n, text(a, 1)).into_iter().flat_map(|r| [r.x, r.y, r.w, r.h]).map(V::Number).collect()),
            Op::viewport => {
                let (w, h) = p.viewport();
                V::List(alloc::vec![V::Number(w), V::Number(h)])
            }
            Op::scroll => {
                let (x, y) = p.scroll(node(a, 0));
                V::List(alloc::vec![V::Number(x), V::Number(y)])
            }
            Op::setScroll => {
                self.work.changed = true;
                let el = node(a, 0);
                let was = p.scroll(el);
                p.set_scroll(el, num(a, 1), num(a, 2));
                // (A relative scroll: which way it really went, for `scroll-state(scrolled)`.)
                if flag(a, 3) {
                    let now = p.scroll(el);
                    let way = |d: f64| if d > 0.25 { 1 } else if d < -0.25 { -1 } else { 0 };
                    let (x, y) = (way(now.0 - was.0), way(now.1 - was.1));
                    if (x, y) != (0, 0) {
                        p.scrolled_toward(el, x, y);
                    }
                }
                V::Undefined
            }
            Op::redraw => {
                self.work.changed = true;
                p.redraw();
                V::Undefined
            }
            Op::forget => {
                p.forget(n);
                V::Undefined
            }
            Op::loadText => self.load(text(a, 0)).map_or(V::Null, |r| V::String(r.body)),
            Op::field => {
                self.work.changed = true;
                let value = match a.get(1) {
                    Some(V::String(t)) => Some(t.as_str()),
                    _ => None,
                };
                let checked = match a.get(2) {
                    Some(V::Bool(b)) => Some(*b),
                    _ => None,
                };
                p.set_field(n, value, checked, flag(a, 3));
                V::Undefined
            }
            Op::focus => {
                // (node or null, is it shown with a ring, then each host: its number, does it delegate)
                let at = node(a, 0);
                let hosts = (2..a.len()).step_by(2).filter_map(|i| Some((node(a, i)?, flag(a, i + 1)))).collect();
                self.focus = Rc::new(selectors::Focused { at, visible: flag(a, 1), hosts, ..(*self.focus).clone() });
                p.pointed(&self.focus);
                p.focused(at);
                V::Undefined
            }
            Op::marks => {
                p.set_marks(n, text(a, 1));
                V::Undefined
            }
            // (media type, text) of a script that a worker needs at once.
            Op::loadScript => self.load(text(a, 0)).map_or(V::Null, |r| V::List(alloc::vec![V::String(r.content_type), V::String(r.body)])),
            Op::blobKeep => {
                self.local.keep(text(a, 0), text(a, 1), bytes(a, 2));
                V::Undefined
            }
            Op::blobDrop => {
                self.local.drop(text(a, 0));
                V::Undefined
            }
        })
    }
}

/// Numbers from place `i` on.
fn nums<const N: usize>(a: &[V], i: usize) -> [f64; N] {
    core::array::from_fn(|k| num(a, i + k))
}

/// The contexts that make sound, and the sounds and waves that scripts hold, by number.
#[derive(Default)]
struct Sounds {
    last: u32,
    contexts: BTreeMap<u32, Audio>,
    kept: BTreeMap<u32, Rc<Sound>>,
    waves: BTreeMap<u32, Rc<Wave>>,
    /// The simple waves: square, sawtooth, triangle.
    simple: [Option<Rc<Wave>>; 4],
    /// The Opus encoders of the recorders (MediaRecorder), by the recorder's number.
    opus: BTreeMap<u32, OpusRec>,
}

/// One recorder's sound: samples brought to 48 kHz, then 20 ms packets.
struct OpusRec {
    enc: cyber_media::opus::Encoder,
    /// Samples at the page's rate not used yet (the first one is the last used), and where we are between them.
    inbuf: [Vec<f32>; 2],
    pos: f64,
    /// At 48 kHz, interleaved, waiting for a whole packet.
    pend: Vec<f32>,
}

impl OpusRec {
    fn feed(&mut self, rate: f64, ch: [Vec<f32>; 2]) -> Vec<V> {
        let c = self.enc.channels() as usize;
        let step = if rate > 0.0 && rate.is_finite() { rate / 48_000.0 } else { 1.0 };
        for (b, x) in self.inbuf.iter_mut().zip(ch) {
            b.extend_from_slice(&x);
        }
        let n = self.inbuf[0].len().min(self.inbuf[1].len());
        while self.pos + 1.0 < n as f64 {
            let i = self.pos as usize;
            let f = (self.pos - i as f64) as f32;
            for k in 0..c {
                let b = &self.inbuf[k];
                self.pend.push(b[i] + (b[i + 1] - b[i]) * f);
            }
            self.pos += step;
        }
        let used = (self.pos as usize).min(n);
        for b in self.inbuf.iter_mut() {
            b.drain(..used.min(b.len()));
        }
        self.pos -= used as f64;
        self.packets(false)
    }
    fn packets(&mut self, last: bool) -> Vec<V> {
        let c = self.enc.channels() as usize;
        let step = cyber_media::opus::FRAME * c;
        if last {
            // The rest, then one packet more for the samples the decoder gives late.
            let k = self.pend.len().div_ceil(step) * step + step;
            self.pend.resize(k, 0.0);
        }
        let mut out = Vec::new();
        while self.pend.len() >= step {
            out.push(V::Bytes(self.enc.encode(&self.pend[..step])));
            self.pend.drain(..step);
        }
        out
    }
}

fn floats(v: &V) -> Vec<f32> {
    match v {
        V::Bytes(b) => b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
        _ => Vec::new(),
    }
}
fn float_bytes(c: &[f32]) -> V {
    V::Bytes(c.iter().flat_map(|x| x.to_le_bytes()).collect())
}

impl<P: Pagina + 'static> Bridge<P> {
    /// Web Audio: `n` = the context (0 = none in particular), then what to do (87-sunet.js).
    #[inline(never)]
    fn sound(&mut self, n: u32, a: &[V]) -> V {
        let what = text(a, 1);
        let z = &mut self.sounds;
        let u = |i: usize| num(a, i).clamp(0.0, u32::MAX as f64) as u32;
        let rest = |i: usize| a.get(i..).unwrap_or(&[]);
        let number = |z: &mut Sounds| {
            z.last += 1;
            z.last
        };
        match what {
            "open" => {
                let id = number(z);
                z.contexts.insert(id, Audio::new(num(a, 2), u(3) as usize, u(4) as usize));
                return V::Number(id as f64);
            }
            "close" => {
                z.contexts.remove(&n);
                self.page.stop_sound(n);
                return V::Undefined;
            }
            "rate" => return V::Number(self.page.sound_rate()),
            "allowed" => return V::Bool(self.page.may_sound()),
            "keep" => {
                let id = number(z);
                z.kept.insert(id, Rc::new(Sound { rate: num(a, 2), ch: rest(3).iter().map(floats).collect() }));
                return V::Number(id as f64);
            }
            "samples" => return z.kept.get(&u(2)).map_or(V::Null, |s| V::List(s.ch.iter().map(|c| float_bytes(c)).collect())),
            "forget" => {
                let _ = (z.kept.remove(&u(2)), z.waves.remove(&u(2)));
                return V::Undefined;
            }
            "newWave" => {
                let id = number(z);
                let w = Wave::new(&floats(&a[2]), a.get(3).map(floats).unwrap_or_default().as_slice(), flag(a, 4), false);
                z.waves.insert(id, Rc::new(w));
                return V::Number(id as f64);
            }
            // A recorder's sound: (recorder, rate, channels, bits per second, then the two channels as floats or a
            // number of silent samples) → the new Opus packets.
            "opus" => {
                let id = u(2);
                if !z.opus.contains_key(&id) {
                    let Some(enc) = cyber_media::opus::Encoder::new(if u(4) >= 2 { 2 } else { 1 }, u(5)) else { return V::Null };
                    z.opus.insert(id, OpusRec { enc, inbuf: [alloc::vec![0.0], alloc::vec![0.0]], pos: 0.0, pend: Vec::new() });
                }
                let chan = |v: Option<&V>| match v {
                    Some(V::Number(k)) => alloc::vec![0.0; k.clamp(0.0, 4_800_000.0) as usize],
                    Some(v) => floats(v),
                    None => Vec::new(),
                };
                let (l, r) = (chan(a.get(6)), chan(a.get(7)));
                let r = if a.get(7).is_none() { l.clone() } else { r };
                let rate = num(a, 3);
                return z.opus.get_mut(&id).map_or(V::Null, |o| V::List(o.feed(rate, [l, r])));
            }
            "opus end" => return z.opus.remove(&u(2)).map_or(V::List(Vec::new()), |mut o| V::List(o.packets(true))),
            "decode" => {
                let b = bytes(a, 2);
                let s = sunet::own(b).or_else(|| self.page.decode_sound(b));
                let Some(s) = s.filter(|s| s.rate > 0.0 && s.ch.first().is_some_and(|c| !c.is_empty() && s.ch.iter().all(|d| d.len() == c.len()))) else { return V::Null };
                // At the rate of the context, the sound must still fit an AudioBuffer (its length is an unsigned long)
                // and our memory: otherwise "EncodingError", as nothing in Web Audio says to cut it.
                let frames = cyber_js::numbers::ceil(s.ch[0].len() as f64 / (s.rate / num(a, 3)) - 1e-9);
                if !(frames <= u32::MAX as f64 && frames * s.ch.len() as f64 <= (1u64 << 27) as f64) {
                    return V::Null;
                }
                let s = sunet::at_rate(&s, num(a, 3));
                let z = &mut self.sounds;
                let id = number(z);
                let (c, l) = (s.ch.len(), s.ch[0].len());
                z.kept.insert(id, Rc::new(s));
                return V::List(alloc::vec![V::Number(id as f64), V::Number(c as f64), V::Number(l as f64)]);
            }
            _ => {}
        }
        let Sounds { contexts, kept, waves, simple, .. } = z;
        let Some(c) = contexts.get_mut(&n) else { return V::Null };
        let (rate, t) = (c.rate, c.time());
        let pair = |(m, p): (Vec<f32>, Vec<f32>)| V::List(alloc::vec![float_bytes(&m), float_bytes(&p)]);
        match what {
            "frame" => return V::Number(c.frame as f64),
            "node" => {
                let l: Vec<f64> = (3..a.len()).map(|i| num(a, i)).collect();
                return V::Number(c.node(text(a, 2), &l) as f64);
            }
            "drop" => c.drop(u(2)),
            "set" => c.set(u(2), text(a, 3), num(a, 4)),
            "connect" => c.connect(u(2), u(3), u(4), u(5) as usize, flag(a, 6), flag(a, 7)),
            "param" => c.set_param(u(2), u(3) as usize, u(4) as u8, num(a, 5)),
            "value" => return c.param_mut(u(2), u(3) as usize).map_or(V::Null, |p| V::Number(p.now)),
            "clash" => {
                let d = match a.get(5) {
                    Some(V::Number(d)) => Some(*d),
                    _ => None,
                };
                return V::Bool(c.param_mut(u(2), u(3) as usize).is_some_and(|p| p.clash(num(a, 4), d)));
            }
            "event" => {
                let (at, v) = (num(a, 5), num(a, 6));
                let e = match u(4) {
                    0 => Event::Set(at, v),
                    1 => Event::Linear(at, v),
                    2 => Event::Exponential(at, v),
                    _ => Event::Target(at, v, num(a, 7)),
                };
                if let Some(p) = c.param_mut(u(2), u(3) as usize) {
                    p.add(e, t);
                }
            }
            "curve" => {
                let l = a.get(6).map(floats).unwrap_or_default();
                if let Some(p) = c.param_mut(u(2), u(3) as usize) {
                    p.add(Event::Curve(num(a, 4), num(a, 5), Rc::new(l)), t);
                }
            }
            "cancel" => {
                if let Some(p) = c.param_mut(u(2), u(3) as usize) {
                    if flag(a, 5) { p.hold(num(a, 4)) } else { p.cancel(num(a, 4)) }
                }
            }
            "sound" => {
                let s = node(a, 3).and_then(|k| kept.get(&k)).cloned();
                c.set_sound(u(2), s, flag(a, 4));
            }
            "shape" => c.set_curve(u(2), a.get(3).filter(|v| matches!(v, V::Bytes(_))).map(floats)),
            "wave of" => {
                let k = num(a, 3);
                let w = if k < 0.0 {
                    let i = ((-k) as usize - 1).min(3);
                    Some(simple[i].get_or_insert_with(|| Rc::new(sunet::simple_wave(i as u8))).clone())
                } else {
                    waves.get(&(k as u32)).cloned()
                };
                if let Some(w) = w {
                    c.set_wave(u(2), w);
                }
            }
            "biquad" => return pair(sunet::biquad_response(u(2) as u8, nums(a, 3), rate, &a.get(7).map(floats).unwrap_or_default())),
            "iir" => {
                let l: Vec<f64> = (4..a.len()).map(|i| num(a, i)).collect();
                let (b, d) = l.split_at((u(3) as usize).min(l.len()));
                return pair(sunet::response(b, d, rate, &a.get(2).map(floats).unwrap_or_default()));
            }
            "reduction" => return V::Number(c.reduction(u(2))),
            "wave" => return float_bytes(&c.wave_now(u(2))),
            "spectrum" => return float_bytes(&c.spectrum(u(2))),
            "render" => {
                let (kind, id) = match c.render(num(a, 2) as u64) {
                    Stop::Done => (0, 0),
                    Stop::Script(id) => (1, id),
                    Stop::Worklet(id) => (2, id),
                };
                let work = core::mem::take(&mut c.work);
                return V::List([kind as f64, id as f64, work as f64].map(V::Number).into());
            }
            "ended" => return list(core::mem::take(&mut c.ended)),
            "tap" => {
                if flag(a, 3) {
                    c.taps.entry(u(2)).or_default();
                } else {
                    c.taps.remove(&u(2));
                }
            }
            // A node's output for another context: [2] node, [3] the listener's number, [4] on or off; what came since
            // (its channels); more for a feed node ([2] node, [3] their rate, then the channels).
            "send" => {
                if flag(a, 4) {
                    c.sends.entry((u(2), u(3))).or_default();
                } else {
                    c.sends.remove(&(u(2), u(3)));
                }
            }
            "sent" => return c.sends.get_mut(&(u(2), u(3))).map_or(V::Null, |t| V::List(t.iter_mut().map(|t| float_bytes(&core::mem::take(t))).collect())),
            "feed" => {
                let ch: Vec<Vec<f32>> = rest(4).iter().map(floats).collect();
                c.feed(u(2), num(a, 3), Some(&ch));
            }
            "unfeed" => {
                let r = c.rate;
                c.feed(u(2), r, None);
            }
            "tapped" => return c.taps.get_mut(&u(2)).map_or(V::Null, |t| V::List(t.iter_mut().map(|t| float_bytes(&core::mem::take(t))).collect())),
            "heard" => return V::List(c.heard(u(2)).iter().map(|c| float_bytes(c)).collect()),
            "answered" => c.answered(u(2), rest(3).iter().map(floats).collect()),
            "worklet param" => c.worklet_param(u(2), num(a, 3), num(a, 4), num(a, 5), flag(a, 6)),
            "worklet in" => {
                let (ins, params) = c.worklet_inputs(u(2));
                let counts = c.worklet_outputs(u(2), &ins);
                return V::List(alloc::vec![
                    V::List(ins.iter().map(|i| V::List(i.iter().map(|c| float_bytes(c)).collect())).collect()),
                    V::List(params.iter().map(|c| float_bytes(c)).collect()),
                    V::List(counts.into_iter().map(|k| V::Number(k as f64)).collect()),
                ]);
            }
            "worklet out" => {
                // (node, how many channels each output has …, the channels …)
                let counts: Vec<usize> = rest(3).iter().take_while(|v| matches!(v, V::Number(_))).map(|v| if let V::Number(n) = v { *n as usize } else { 0 }).collect();
                let mut ch = rest(3 + counts.len()).iter().map(floats);
                let outs = counts.iter().map(|k| ch.by_ref().take(*k).collect()).collect();
                c.worklet_gives(u(2), outs);
            }
            "result" => return V::List(c.result.iter_mut().map(|c| float_bytes(&core::mem::take(c))).collect()),
            "play" => {
                let ch: Vec<Vec<f32>> = c.result.iter_mut().map(core::mem::take).collect();
                if flag(a, 2) && ch.first().is_some_and(|c| !c.is_empty()) {
                    self.page.play_sound(n, rate, &ch);
                }
            }
            _ => {}
        }
        V::Undefined
    }
}

/// The numbers of `Pagina::play_sound` for our own films: this, with the element's number.
const OWN_SOUND: u32 = 0x8000_0000;

/// WebGL: `n` = the canvas.
#[inline(never)]
fn webgl(d: &mut Drawings, op: Op, n: u32, a: &[V]) -> V {
    match op {
        Op::glNames => return V::List(webgl::NAMES.iter().map(|x| s(x)).collect()),
        Op::glNew => {
            let Some(c) = d.canvases.get(&n) else { return V::Null };
            let g = webgl::Gl::new(flag(a, 1), c.picture.w, c.picture.h, core::array::from_fn(|i| flag(a, i + 2)));
            d.gls.insert(n, Box::new(g));
            return V::Undefined;
        }
        Op::glPicture => {
            // (canvas, picture or canvas, then as for `gl` with `tex`)
            let from = node(a, 1).unwrap_or(0);
            d.refresh(from);
            let Some(mut g) = d.gls.remove(&n) else { return V::Null };
            if let Some(p) = d.pictures.get(&from).map(|p| &**p).or_else(|| d.canvases.get(&from).map(|c| &c.picture)) {
                g.picture(a.get(2..).unwrap_or(&[]), p);
            }
            d.gls.insert(n, g);
            return V::Undefined;
        }
        _ => {}
    }
    let Some(g) = d.gls.get_mut(&n) else { return V::Null };
    match op {
        Op::gl => g.call(num(a, 1) as u32, a.get(2..).unwrap_or(&[])),
        Op::glWork => V::Number(core::mem::take(&mut g.work) as f64),
        _ => V::List(g.extensions().iter().map(|x| s(x)).collect()),
    }
}

impl Drawings {
    /// Brings the pixels of a WebGL canvas up to date.
    fn refresh(&mut self, n: u32) {
        if let (Some(g), Some(c)) = (self.gls.get_mut(&n), self.canvases.get_mut(&n)) {
            g.show(&mut c.picture);
        }
    }
}

/// The drawing functions: `n` = the canvas, picture or path they work on.
#[inline(never)]
fn draw(d: &mut Drawings, op: Op, n: u32, a: &[V]) -> V {
    if !d.gls.is_empty() {
        match op {
            Op::cDraw => d.refresh(node(a, 1).unwrap_or(0)),
            Op::cRead | Op::cSnap | Op::cPng => d.refresh(n),
            Op::cDrop => drop(d.gls.remove(&n)),
            Op::cReset => {
                if let Some(g) = d.gls.get_mut(&n) {
                    g.resize(num(a, 1) as u32, num(a, 2) as u32);
                }
            }
            Op::cEmpty => {
                if let Some(g) = d.gls.get_mut(&n) {
                    g.erase();
                }
            }
            _ => {}
        }
    }
    let side = |i: usize| num(a, i).clamp(0.0, u32::MAX as f64) as u32;
    let int = |i: usize| num(a, i) as i32;
    match op {
        Op::cNew => {
            let id = d.number();
            d.canvases.insert(id, desen::Canvas::new(side(0), side(1), flag(a, 2)));
            return V::Number(id as f64);
        }
        Op::cDrop => {
            let _ = (d.canvases.remove(&n), d.pictures.remove(&n), d.paths.remove(&n));
            return V::Undefined;
        }
        Op::cPicture => return Picture::new(side(0), side(1), bytes(a, 2)).map_or(V::Null, |p| V::Number(d.keep(p) as f64)),
        Op::cColor => {
            let current = nums::<4>(a, 1).map(|v| v as f32);
            // (With a sixth argument: the numbers of Oklab and whether it is written the old way.)
            if flag(a, 5) {
                return match crate::culoare::oklab(text(a, 0), current) {
                    Some((c, old)) => V::List(c.iter().map(|v| V::Number(*v)).chain([V::Bool(old)]).collect()),
                    None => V::Null,
                };
            }
            return match crate::culoare::parse(text(a, 0), current) {
                Some((c, t)) => V::List(c.iter().map(|v| V::Number(*v as f64)).chain([V::String(t)]).collect()),
                None => V::Null,
            };
        }
        // MediaRecorder: [1] = 2, a VP8 frame of quality [2] for recorder [3] (a key frame if [4], or when the
        // canvas changed size) → [the frame, is it a key frame]; [1] = 3, recorder [3] has stopped.
        Op::cPng if num(a, 1) >= 2.0 => {
            let r = num(a, 3) as u32;
            if num(a, 1) != 2.0 {
                d.films.remove(&r);
                return V::Null;
            }
            let Some(c) = d.canvases.get(&n) else { return V::Null };
            let p = &c.picture;
            if p.px.is_empty() {
                return V::Null;
            }
            let fresh = d.films.get(&r).is_none_or(|e| e.size() != (p.w as u32, p.h as u32));
            if fresh {
                let Some(e) = cyber_media::vp8::Encoder::new(p.w as u32, p.h as u32, num(a, 2) as f32) else { return V::Null };
                d.films.insert(r, e);
            }
            let rgba: Vec<u8> = p.px.iter().flat_map(|v| [v[0], v[1], v[2], 255]).collect();
            let Some(e) = d.films.get_mut(&r) else { return V::Null };
            return match e.encode_rgba_frame(&rgba, flag(a, 4) || fresh) {
                Some((b, key)) => V::List(alloc::vec![V::Bytes(b), V::Bool(key)]),
                None => V::Null,
            };
        }
        Op::cPath => return d.path(n, num(a, 1) as u8, a.get(2..).unwrap_or(&[])),
        Op::cPaint => {
            let p = d.paint_from(a);
            if let (Some(c), Some(p)) = (d.canvases.get_mut(&n), p) {
                *(if flag(a, 1) { &mut c.now.stroke } else { &mut c.now.fill }) = p;
            }
            return V::Undefined;
        }
        Op::cDraw => {
            // (A canvas may be drawn on itself.)
            let from = node(a, 1).unwrap_or(0);
            let Some(mut c) = d.canvases.remove(&n) else { return V::Number(0.0) };
            let (s, t) = (nums::<4>(a, 2), nums::<4>(a, 6));
            if from == n {
                if let Some(copy) = c.picture.part(0, 0, c.picture.w, c.picture.h) {
                    c.image(&copy, s, t);
                }
            } else if let Some(p) = d.pictures.get(&from).cloned() {
                c.image(&p, s, t);
            } else if let Some(o) = d.canvases.get(&from) {
                c.image(&o.picture, s, t);
            }
            let work = c.worked();
            d.canvases.insert(n, c);
            return V::Number(work);
        }
        _ => {}
    }
    let Some(c) = d.canvases.get_mut(&n) else { return V::Null };
    let path = |i: usize| node(a, i).and_then(|k| d.paths.get(&k));
    match op {
        Op::cReset => c.reset(side(1), side(2)),
        Op::cEmpty => c.empty(),
        Op::cSave => c.save(),
        Op::cRestore => c.restore(),
        Op::cMatrix => c.now.m = nums(a, 1),
        Op::cSet => c.set(num(a, 1) as u8, num(a, 2)),
        Op::cDash => c.now.pen.dash = (1..a.len()).map(|i| num(a, i)).collect(),
        Op::cShadow => {
            let v = nums::<7>(a, 1);
            c.now.shadow = ([v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32], [v[4], v[5]], v[6].min(2000.0));
        }
        Op::cFilter => {
            let (mut i, mut list) = (1, Vec::new());
            while i < a.len() {
                let kind = num(a, i) as u8;
                list.push(match kind {
                    0 => desen::Effect::Blur(num(a, i + 1).min(250.0)),
                    1 => desen::Effect::Colors(core::array::from_fn(|k| num(a, i + 1 + k) as f32)),
                    _ => desen::Effect::Shadow(nums::<4>(a, i + 1).map(|v| v as f32), nums(a, i + 5), num(a, i + 7).min(250.0)),
                });
                i += [2, 21, 8][(kind as usize).min(2)];
            }
            c.now.filter = alloc::rc::Rc::new(list);
        }
        Op::cFill => c.fill(path(2), flag(a, 1)),
        Op::cStroke => c.stroke(path(1)),
        Op::cClip => c.clip(path(2), flag(a, 1)),
        Op::cRect => c.rect(num(a, 1) as u8, num(a, 2), num(a, 3), num(a, 4), num(a, 5)),
        Op::cHit => {
            let p = [num(a, 2), num(a, 3)];
            return V::Bool(if flag(a, 1) { c.in_stroke(path(5), p) } else { c.in_path(path(5), p, flag(a, 4)) });
        }
        Op::cRead => return c.picture.part(int(1), int(2), side(3), side(4)).map_or(V::Null, |p| V::Bytes(p.bytes())),
        Op::cWrite => c.put(bytes(a, 1), int(2), int(3), int(4), int(5), [int(6), int(7), int(8), int(9)]),
        Op::cSnap => {
            let p = c.picture.part(int(1), int(2), side(3), side(4));
            return p.map_or(V::Null, |p| V::Number(d.keep(p) as f64));
        }
        // [1] = 1: JPEG of quality [2] (then a list: the bytes and whether they are JPEG).
        Op::cPng => {
            if c.picture.px.is_empty() {
                return V::Null;
            }
            if num(a, 1) == 1.0 {
                if let Some(j) = desen::jpeg(&c.picture, num(a, 2)) {
                    return V::List(alloc::vec![V::Bytes(j), V::Bool(true)]);
                }
                return V::List(alloc::vec![V::Bytes(desen::png(&c.picture)), V::Bool(false)]);
            }
            return V::Bytes(desen::png(&c.picture));
        }
        _ => {}
    }
    V::Number(c.worked())
}

impl Drawings {
    /// The path functions (the kinds are those of 87-canvas.js).
    fn path(&mut self, n: u32, kind: u8, a: &[V]) -> V {
        if kind == 11 {
            let id = self.number();
            self.paths.insert(id, desen::Path::default());
            return V::Number(id as f64);
        }
        let other = if kind == 9 { node(a, 0).and_then(|k| self.paths.get(&k)).cloned() } else { None };
        let (p, m) = match self.canvases.get_mut(&n) {
            Some(c) => (&mut c.path, c.now.m),
            None => match self.paths.get_mut(&n) {
                Some(p) => (p, desen::SAME),
                None => return V::Undefined,
            },
        };
        let v = nums::<12>(a, 0);
        let at = |i: usize| desen::at(&m, [v[i], v[i + 1]]);
        match kind {
            0 => p.move_to(at(0)),
            1 => p.line_to(at(0)),
            2 => p.quad_to(at(0), at(2)),
            3 => p.cubic_to(at(0), at(2), at(4)),
            4 => p.close(),
            5 => p.rect(&m, v[0], v[1], v[2], v[3]),
            6 => p.round_rect(&m, [v[0], v[1], v[2], v[3]], core::array::from_fn(|i| v[4 + i])),
            7 => p.ellipse(&m, [v[0], v[1]], v[2], v[3], v[4], v[5], v[6], v[7] != 0.0),
            8 => p.arc_to(&m, [v[0], v[1]], [v[2], v[3]], v[4]),
            9 => {
                if let Some(o) = other {
                    p.add_path(&o, &nums(a, 1));
                }
            }
            10 => *p = desen::Path::default(),
            12 => p.svg(text(a, 0)),
            13 => {
                let old = core::mem::take(p);
                p.add_path(&old, &nums(a, 0));
            }
            _ => {}
        }
        V::Undefined
    }
    /// Questions about the path of an SVG element: (its text, 0 = the length, 1 = the place after so much of it,
    /// 2 = the rectangle around it seen through a matrix, 3 = is the point in it; with a pen: 4 = is the point on its stroke,
    /// 5 = the rectangle around the stroke).
    fn trace(&mut self, a: &[V]) -> V {
        let d = text(a, 0);
        let i = self.traces.iter().position(|t| t.0 == d).unwrap_or_else(|| {
            let mut p = desen::Path::default();
            p.svg(d);
            if self.traces.len() >= 16 {
                self.traces.remove(0);
            }
            self.traces.push((d.to_string(), p, None));
            self.traces.len() - 1
        });
        let Some((_, path, measured)) = self.traces.get_mut(i) else { return V::Null };
        let list = |v: &[f64]| V::List(v.iter().map(|x| V::Number(*x)).collect());
        match num(a, 1) as u8 {
            0 => V::Number(measured.get_or_insert_with(|| crate::traseu::Measured::new(path)).total),
            1 => measured.get_or_insert_with(|| crate::traseu::Measured::new(path)).at(num(a, 2)).map_or(V::Null, |p| list(&p)),
            2 => crate::traseu::bounds(path, &nums(a, 2)).map_or(V::Null, |b| list(&b)),
            3 => V::Bool(path.holds([num(a, 2), num(a, 3)], flag(a, 4))),
            how => {
                let (count, i) = (num(a, 7) as usize, 8);
                let pen = desen::Pen {
                    width: num(a, 2),
                    cap: [desen::Cap::Butt, desen::Cap::Round, desen::Cap::Square][(num(a, 3) as usize).min(2)],
                    join: [desen::Join::Miter, desen::Join::Round, desen::Join::Bevel][(num(a, 4) as usize).min(2)],
                    miter: num(a, 5),
                    dash_at: num(a, 6),
                    dash: (i..a.len().min(i + count)).map(|i| num(a, i)).collect(),
                };
                if how == 4 {
                    return V::Bool(path.stroke_holds([num(a, i + count), num(a, i + count + 1)], &pen));
                }
                path.stroke_bounds(&pen, &nums(a, i + count)).map_or(V::Null, |b| list(&b))
            }
        }
    }
    fn paint_from(&self, a: &[V]) -> Option<Paint> {
        let color = |i: usize| nums::<4>(a, i).map(|v| v as f32);
        let stops = |from: usize| alloc::rc::Rc::new((from..a.len()).step_by(5).map(|i| (num(a, i) as f32, color(i + 1))).collect::<Vec<_>>());
        Some(match num(a, 2) as u8 {
            0 => Paint::Color(color(3)),
            1 => Paint::Linear { p: nums(a, 3), stops: stops(7) },
            2 => Paint::Radial { p: nums(a, 3), stops: stops(9) },
            3 => Paint::Conic { angle: num(a, 3), c: nums(a, 4), stops: stops(6) },
            _ => {
                let edge = |i: usize| if num(a, i) == 0.0 { Edge::Again } else { Edge::Nothing };
                Paint::Pattern { picture: self.pictures.get(&node(a, 3)?)?.clone(), x: edge(4), y: edge(5), m: nums(a, 6) }
            }
        })
    }
}

impl<P: Pagina> Bridge<P> {
    /// Pictures and letters from the page engine. (Apart from `call`, which has to stay light.)
    #[inline(never)]
    fn from_engine(&mut self, op: Op, n: Node, a: &[V]) -> V {
        let p = &mut self.page;
        match op {
            Op::cNode => p.picture_of(n).and_then(|(w, h, b)| Picture::new(w, h, &b)).map_or(V::Null, |x| V::Number(self.drawings.keep(x) as f64)),
            Op::cDecode => match p.decode_picture(text(a, 0), bytes(a, 1)).and_then(|(w, h, b)| Picture::new(w, h, &b)).or_else(|| desen::own_picture(bytes(a, 1))) {
                Some(x) => {
                    let (w, h) = (x.w as f64, x.h as f64);
                    V::List(alloc::vec![V::Number(self.drawings.keep(x) as f64), V::Number(w), V::Number(h)])
                }
                None => V::Null,
            },
            Op::loadsFonts => V::Bool(p.loads_fonts()),
            Op::addFont => V::Bool(p.add_font(num(a, 0) as u32, text(a, 1), text(a, 2), bytes(a, 3))),
            Op::dropFont => {
                p.drop_font(num(a, 0) as u32);
                V::Undefined
            }
            Op::localFont => V::Bool(p.local_font(num(a, 0) as u32, text(a, 1), text(a, 2))),
            Op::cText => {
                let t = p.text_shape(text(a, 1), text(a, 2), num(a, 3), num(a, 4));
                self.text_drawn(t)
            }
            Op::trace => self.drawings.trace(a),
            _ => V::Null,
        }
    }

    /// The outline of a text is kept as a path: [its number, width, ascent, descent, left, top, right, bottom].
    fn text_drawn(&mut self, t: crate::tree::TextShape) -> V {
        let mut p = desen::Path::default();
        let b = p.letters(&t.outline);
        let id = self.drawings.number();
        self.drawings.paths.insert(id, p);
        V::List([id as f64, t.width, t.ascent, t.descent, b[0], b[1], b[2], b[3]].map(V::Number).to_vec())
    }

    /// The hash that the import map of a window gives for an address.
    pub(crate) fn expected(&self, window: u32, url: &str) -> &str {
        self.maps.get(&window).map_or("", |m| m.expected(url))
    }
}

impl<P: Pagina + 'static> Host for Bridge<P> {
    fn print(&mut self, text: &str) {
        self.page.log(text);
    }
    fn now_ms(&mut self) -> f64 {
        self.page.now_ms()
    }
    fn time_zone(&mut self) -> Option<String> {
        self.page.time_zone()
    }
    fn random_u64(&mut self) -> u64 {
        self.page.random_u64()
    }
    fn load_module(&mut self, specifier: &str, referrer: &str) -> Option<(String, String)> {
        let u = self.resolve_module(specifier, referrer)?;
        let r = self.load(&u)?;
        if !crate::loading::intact(self.expected(self.map_of, &u), &r.body) {
            return None;
        }
        Some((u, r.body))
    }
    fn module_url(&mut self, module: &str) -> Option<String> {
        Some(module.to_string())
    }
    fn resolve_module(&mut self, specifier: &str, referrer: &str) -> Option<String> {
        self.maps.entry(self.map_of).or_default().resolve(specifier, referrer)
    }
    fn modules_for(&mut self, global: u32) {
        self.map_of = global;
    }
    fn import_later(&mut self, id: u32, url: &str, kind: u8) -> bool {
        // (Bytes are only for those who load at once.)
        if kind != 3 {
            self.news.push_back(News::Import { id, url: url.to_string(), kind });
        }
        kind != 3
    }
    fn dead_groups(&mut self) -> Vec<Vec<u32>> {
        self.closed_groups()
    }

    /// Only the prelude ever sees this object.
    fn host_get(&mut self, obj: u64, key: &str) -> Option<V> {
        if obj != 0 {
            return None;
        }
        OPS.iter().position(|(n, _)| *n == key).map(|i| V::Function(i as u64))
    }
    fn host_call(&mut self, func: u64, _this: Option<u64>, args: &[V]) -> Result<V, String> {
        match OPS.get(func as usize) {
            Some((_, op)) => self.call(*op, args),
            None => Err("not a function of the page".into()),
        }
    }
}

impl<P: Pagina> Bridge<P> {
    /// An external script or the page of a frame.
    pub(crate) fn load(&mut self, url: &str) -> Option<Resource> {
        if is_local(url) { self.local.load(url) } else { self.page.load(url) }
    }
}

/// What the service worker of a site did with the page asked from it (`Page::open_through`).
#[derive(Clone, PartialEq, Debug)]
pub enum Opened {
    /// It has nothing to say: bring the page from the network, as always.
    Network,
    /// The page is at this address: begin again with it (it may be of another site).
    Redirect(String),
    /// This is the page; its address is the one asked for.
    Page(Response),
    /// It cannot be shown (why, for the log).
    Failed(String),
}

/// One thing of the page as it is told to somebody who does not see it (`Page::heard`).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Heard {
    /// An element, or a text (then `role` is "text").
    pub node: Node,
    /// What it is inside of, for the listener; `None` = the page itself.
    pub parent: Option<Node>,
    /// The role of WAI-ARIA ("button", "link", "heading", "list"…), or a word like "html-summary", "html-video" for what has none.
    pub role: String,
    pub name: String,
    pub description: String,
    /// What else is known, by the names of WAI-ARIA without `aria-`: `checked`, `pressed`, `expanded`, `selected` ("true", "false",
    /// "mixed"), `disabled`, `readonly`, `required`, `invalid`, `level`, `value`, `valuenow`, `valuemin`, `valuemax`, `valuetext`,
    /// `posinset` and `setsize` ("3 of 7"), `haspopup`, `current`, `live`, `focusable`, `focused`, `protected` (a password), `url`…
    pub states: Vec<(String, String)>,
    pub children: Vec<Node>,
}

/// A page with its scripts: one JavaScript engine over one [`Pagina`].
pub struct Page<P: Pagina + 'static> {
    engine: Engine<Bridge<P>>,
    pub(crate) loader: Loader,
}

impl<P: Pagina + 'static> Page<P> {
    /// Makes the engine and runs the prelude. An error here is a defect of ours, not of the page.
    pub fn new(page: P, limits: Limits) -> Result<Self, JsError> {
        Self::with_prelude(page, limits, &mut None)
    }

    /// The same, with the prelude kept in `cache` (first `None`) for the next pages: they start twice as fast.
    pub fn with_prelude(page: P, limits: Limits, cache: &mut Option<Prelude>) -> Result<Self, JsError> {
        let mut engine = Engine::new(Bridge { page, hooks: BTreeMap::new(), selectors: Vec::new(), watch: 0, mirrors: false, targets: BTreeMap::new(), loose: Vec::new(), loose_mark: LOOSE, closed: 0, dead_docs: Vec::new(), loose_groups: Vec::new(), hosts: BTreeMap::new(), shadows: BTreeMap::new(), focus: Rc::default(), maps: BTreeMap::new(), map_of: 0, drawings: Drawings::default(), shown: BTreeMap::new(), vp8: BTreeMap::new(), vp8_enc: BTreeMap::new(), own: BTreeMap::new(), ears: BTreeMap::new(), twins: BTreeMap::new(), caps: BTreeMap::new(), cap_taps: BTreeMap::new(), audio_dec: BTreeMap::new(), audio_enc: BTreeMap::new(),
            sounds: Sounds::default(), feeds: Default::default(), rules: Default::default(), streams: Default::default(), packs: Default::default(), local: Local::default(), news: VecDeque::new(), marked: Vec::new(), apart: BTreeMap::new(), doubled: BTreeSet::new(), policed: false, work: Work::default() }, limits);
        let compiled = match cache {
            Some(p) => p.clone(),
            None => cache.insert(engine.compile_prelude(&prelude())?).clone(),
        };
        engine.set_prelude(&compiled);
        engine.run_prelude(&[V::Object(0)])?;
        // Nothing in the page refers to these functions: only we do.
        let hooks: Vec<u32> = engine.host().hooks.values().copied().collect();
        for f in hooks {
            engine.keep_alive(f);
        }
        if let Some(f) = engine.host().hooks.get("styleModule").copied() {
            engine.set_sheet_maker(f);
        }
        Ok(Page { engine, loader: Loader::default() })
    }

    pub fn page(&self) -> &P {
        &self.engine.host().page
    }
    pub fn page_mut(&mut self) -> &mut P {
        &mut self.engine.host_mut().page
    }
    pub fn engine(&mut self) -> &mut Engine<Bridge<P>> {
        &mut self.engine
    }

    /// Calls a function registered by the prelude, then the promise jobs.
    pub(crate) fn hook(&mut self, name: &str, args: &[V]) -> V {
        let v = self.hook_alone(name, args);
        self.jobs();
        v
    }

    /// The same without the promise jobs: more of the same work follows.
    pub(crate) fn hook_alone(&mut self, name: &str, args: &[V]) -> V {
        let Some(f) = self.engine.host().hooks.get(name).copied() else { return V::Undefined };
        let r = self.engine.call_js(f, args);
        let v = match r {
            Ok(v) => v,
            Err(e) => {
                self.stopped(&e);
                self.page_mut().log(&format!("[{name}] {}", describe(&e)));
                V::Undefined
            }
        };
        v
    }

    /// After a stop that nobody could catch the prelude did not see the end of what it was doing: it is told.
    fn stopped(&mut self, e: &JsError) {
        self.engine.new_task();
        if matches!(e, JsError::Thrown { .. } | JsError::Syntax(_)) {
            return;
        }
        if let Some(f) = self.engine.host().hooks.get("stopped").copied() {
            let _ = self.engine.call_js(f, &[]);
            self.engine.new_task();
        }
    }

    pub(crate) fn jobs(&mut self) {
        // (Jobs that belong to a script are part of it.)
        let alone = self.engine.host().work.since.is_none() && self.engine.has_jobs();
        let mut from = 0.0;
        if alone {
            let h = self.engine.host_mut();
            from = h.page.now_ms();
            (h.work.since, h.work.spent) = (Some(from), [0.0; 3]);
        }
        if let Err(e) = self.engine.run_jobs() {
            self.stopped(&e);
            self.page_mut().log(&describe(&e));
        }
        if alone {
            let took = self.page_mut().now_ms() - from;
            let w = &mut self.engine.host_mut().work;
            w.since = None;
            if took >= 5.0 {
                w.task.get_or_insert(from);
                let [a, b, c] = w.spent;
                self.hook("jobsRan", &[V::Number(from), V::Number(a), V::Number(b), V::Number(c)]);
            }
        }
        // It puts a task of its own in the queue, so the next jobs are those of that task.
        if self.engine.has_rejections() && self.hook("rejections", &[]) == V::Bool(true) {
            self.loader.telling += 1;
        }
    }

    /// `Bridge::at_work`.
    pub(crate) fn work(&mut self, what: f64) -> V {
        self.engine.host_mut().at_work(what)
    }

    /// The task of now is over (a task of the page, or one piece of its loading).
    pub(crate) fn task_ends(&mut self) {
        let w = &mut self.engine.host_mut().work;
        let task = w.task.take();
        w.since = None;
        if !core::mem::take(&mut w.long) {
            return;
        }
        let (Some(task), changed) = (task, w.changed) else { return };
        let now = self.page_mut().now_ms();
        self.engine.new_task();
        self.hook("taskEnds", &[V::Number(task), V::Number(now), V::Bool(changed)]);
        self.engine.host_mut().work.task = None;
    }

    /// For a page engine that measures itself: how long (in milliseconds) the styles and the layout of the frame that it is about to tell
    /// (`painted`) have taken. Sites see it in `long-animation-frame`.
    pub fn frame_took(&mut self, style: f64, layout: f64) {
        self.engine.host_mut().frame_took(style, layout);
    }

    /// Runs one classic script as a task of the page; an uncaught error goes to `window.onerror`.
    pub fn run_script(&mut self, source: &str, name: &str) -> Result<(), JsError> {
        self.engine.new_task();
        self.work(0.0);
        let r = self.by_host(|e| e.eval_script(source, name));
        let r = self.finish(r, None);
        self.settle();
        r
    }

    /// While a script of the host runs, the page's promise jobs wait, as they do for the scripts of the page.
    fn by_host(&mut self, f: impl FnOnce(&mut Engine<Bridge<P>>) -> Result<(), JsError>) -> Result<(), JsError> {
        let hook = self.engine.host().hooks.get("byHost").copied();
        if let Some(h) = hook {
            let _ = self.engine.call_js(h, &[V::Bool(true)]);
        }
        let r = f(&mut self.engine);
        if let Some(h) = hook {
            let _ = self.engine.call_js(h, &[V::Bool(false)]);
        }
        r
    }

    /// Runs one module script.
    pub fn run_module(&mut self, source: &str, name: &str) -> Result<(), JsError> {
        self.engine.new_task();
        let r = self.by_host(|e| e.eval_module(source, name));
        let r = self.finish(r, None);
        self.settle();
        r
    }

    /// `element` = the script element, when there is one (its window gets the error).
    pub(crate) fn finish(&mut self, r: Result<(), JsError>, element: Option<Node>) -> Result<(), JsError> {
        if let Err(e) = &r {
            let value = self.engine.take_thrown();
            if value.is_none() {
                self.stopped(e);
            }
            self.report(e, value, element);
        }
        self.jobs();
        r
    }

    pub(crate) fn report(&mut self, e: &JsError, value: Option<V>, element: Option<Node>) {
        // The report is work of ours: it has its own budget, even when the script has used up its one.
        self.engine.new_task();
        let known = value.is_some();
        self.hook("error", &[V::String(describe(e)), value.unwrap_or(V::Undefined), V::Bool(known), some(element)]);
    }

    /// What a `blob:` or `data:` address of this page holds: for images, style sheets, downloads.
    pub fn local(&self, url: &str) -> Option<LocalData> {
        self.engine.host().local.get(url)
    }

    /// Have many nodes gathered that perhaps nobody needs?
    pub(crate) fn wants_cleaning(&self) -> bool {
        self.engine.host().loose.len() >= self.engine.host().loose_mark || self.engine.host().closed >= 16
    }

    /// Frees the nodes that are in no page and that no script can reach; how many. The bridge does it by itself when
    /// many have gathered; call it when the machine needs memory.
    pub fn free_unused(&mut self) -> usize {
        let n = match self.hook("unused", &[]) {
            V::Number(n) => n as usize,
            _ => 0,
        };
        let host = self.engine.host_mut();
        // Those that stay are looked at again only after as many new ones.
        host.closed = 0;
        host.loose_mark = LOOSE.max(host.loose.len() * 2);
        n
    }

    /// Makes a worker and runs its script.
    /// `file` = it is already here (or could not be brought).
    pub(crate) fn run_worker(&mut self, url: &str, file: Option<Option<Resource>>) {
        let r = file.unwrap_or_else(|| self.engine.host_mut().load(url));
        let ok = r.is_some();
        let r = r.unwrap_or(Resource { url: String::new(), content_type: String::new(), body: String::new() });
        self.engine.new_task();
        let V::JsObject(global) = self.hook("workerOpen", &[V::Bool(ok), V::String(r.content_type), V::String(r.url.clone())]) else { return };
        self.loader.worker_globals.insert(global);
        let name = if r.url.is_empty() { url } else { &r.url };
        if self.hook("workerModule", &[]) == V::Bool(true) {
            let name = name.to_string();
            self.start_worker_graph(global, &name, &r.body);
            return;
        }
        self.engine.new_task();
        let e = self.engine.eval_script_in(global, &r.body, name, 1);
        if matches!(e, Err(JsError::Syntax(_))) {
            self.hook("workerBroken", &[]);
            return;
        }
        // The error is already reported to the worker.
        let _ = self.finish(e, None);
        self.engine.new_task();
        self.hook("workerStarted", &[]);
    }

    /// May the page engine bring this file for the page, when the request does not come from the bridge: a picture
    /// (`"image"`) or a font (`"font"`) named in a sheet, an imported sheet (`"style"`)? `el` = the element, or the
    /// document. When the policy of the page (CSP) says no, the page is told.
    pub fn may_load(&mut self, el: Node, what: &str, url: &str) -> bool {
        self.engine.new_task();
        self.hook("mayLoad", &[V::Number(el as f64), s(what), s(url)]) != V::Bool(false)
    }

    /// The answer of an exchange started with `Pagina::request`; `Err` = it failed (why).
    pub fn response(&mut self, id: u32, answer: Result<Response, String>) {
        self.engine.new_task();
        let id = V::Number(id as f64);
        match answer {
            Ok(r) => self.hook("network", &[id, V::Number(r.status as f64), V::String(r.status_text), V::String(header_text(&r.headers)), V::Bytes(r.body)]),
            Err(e) => self.hook("network", &[id, V::Number(0.0), V::String(e)]),
        };
        self.settle();
    }

    /// An answer that comes piece by piece (long downloads, `EventSource`): first this, then `response_data` for every
    /// piece and `response_end`. Pages see the bytes as they come; `response` does all of it at once.
    pub fn response_start(&mut self, id: u32, status: u16, status_text: &str, headers: &[(String, String)]) {
        self.engine.new_task();
        self.hook("networkStart", &[V::Number(id as f64), V::Number(status as f64), s(status_text), V::String(header_text(headers))]);
        self.settle();
    }

    /// More of the text of the page itself is here (the page engine has given it to its own parser, opened with only the
    /// beginning of the text), or its end: the reading goes on.
    pub fn more(&mut self) {
        let doc = self.page().document();
        self.loader_goes_on(doc);
        self.settle();
    }

    /// The next bytes, after decompression.
    pub fn response_data(&mut self, id: u32, bytes: Vec<u8>) {
        self.engine.new_task();
        self.hook("networkData", &[V::Number(id as f64), V::Bytes(bytes)]);
        self.settle();
    }

    /// The answer is complete (`Ok`), or the connection broke (`Err`, why).
    pub fn response_end(&mut self, id: u32, how: Result<(), String>) {
        self.engine.new_task();
        self.hook("networkEnd", &[V::Number(id as f64), how.map_or_else(V::String, |()| V::Null)]);
        self.settle();
    }

    /// Something happened on a `WebSocket` connection.
    pub fn socket(&mut self, id: u32, e: SocketEvent) {
        self.engine.new_task();
        let id = V::Number(id as f64);
        let args = match e {
            SocketEvent::Open(protocol) => alloc::vec![id, s("open"), V::String(protocol)],
            SocketEvent::Text(t) => alloc::vec![id, s("text"), V::String(t)],
            SocketEvent::Bytes(b) => alloc::vec![id, s("bytes"), V::Bytes(b)],
            SocketEvent::Close { code, reason, clean } => alloc::vec![id, s("close"), V::Number(code as f64), V::String(reason), V::Bool(clean)],
        };
        self.hook("socket", &args);
        self.settle();
    }

    /// The image (with its size in pixels) or the style sheet of an element has arrived, or could not be loaded.
    pub fn resource_loaded(&mut self, el: Node, ok: bool, width: f64, height: f64) {
        self.engine.new_task();
        self.hook("resource", &[V::Number(el as f64), V::Bool(ok), V::Number(width), V::Number(height)]);
        self.settle();
    }

    /// Has the site of this address a program of its own that may bring the page (a service worker that listens to `fetch`), kept at
    /// an earlier visit? Quick: no engine is needed. Then: a `Page` over an empty tree that has this address, and `open_through`.
    pub fn has_service(page: &mut P, url: &str) -> bool {
        if !page.service_workers() {
            return false;
        }
        let (Some(u), bare) = (Url::parse(url, None), url.split('#').next().unwrap_or("")) else { return false };
        let kept = page.database(&u.origin(), "w/").unwrap_or_default();
        let Some(best) = kept.iter().filter(|(k, _)| k.strip_prefix("w/").is_some_and(|scope| bare.starts_with(scope))).max_by_key(|(k, _)| k.len()) else { return false };
        // (In its scripts, kept in the same text, every quote has a backslash before it.)
        !best.1.windows(17).any(|w| w == b",\"handles\":false")
    }

    /// Asks the service worker for the page itself: `n` = as it came through `Pagina::navigate` (or made by the browser: an address
    /// that the user has written has only `url` and `method`). `reload` = the user wants it fresh. `false` = there is no worker: bring
    /// the page from the network. After it, the usual loop goes on (timers, `request`, `response`) until `opened` says something.
    pub fn open_through(&mut self, n: &Navigation, reload: bool) -> bool {
        self.engine.new_task();
        let side = match n.from {
            From::SameSite => 0.0,
            From::OtherSiteLink => 1.0,
            From::OtherSite => 2.0,
            From::OtherSiteForm => 3.0,
            From::Nobody => 4.0,
        };
        let method = if n.method.is_empty() { "GET" } else { &n.method };
        let asked = self.hook("openThrough", &[s(method), s(&n.content_type), n.body.clone().map_or(V::Null, V::Bytes), s(&n.referrer), V::Number(side), V::Bool(reload), V::Bool(n.by_user)]) == V::Bool(true);
        self.settle();
        asked
    }

    /// What has become of `open_through`; `None` = not known yet. Then, for `Page` and `Network`: open the text in the same tree (its
    /// headers, encoding and type too), call `arrived`, then `load`.
    pub fn opened(&mut self) -> Option<Opened> {
        let mut part = |i: u8| self.hook("opened", &[V::Number(i as f64)]);
        let text = |v: V| if let V::String(t) = v { t } else { String::new() };
        match text(part(0)).as_str() {
            "network" => Some(Opened::Network),
            "redirect" => Some(Opened::Redirect(text(part(1)))),
            "failed" => Some(Opened::Failed(text(part(1)))),
            "page" => {
                let status = if let V::Number(n) = part(1) { n as u16 } else { 200 };
                let status_text = text(part(2));
                let headers = text(part(3)).lines().filter_map(|l| l.split_once(':')).map(|(k, v)| (k.to_string(), v.trim().to_string())).collect();
                let body = if let V::Bytes(b) = part(4) { b } else { Vec::new() };
                Some(Opened::Page(Response { status, status_text, headers, body }))
            }
            _ => None,
        }
    }

    /// The page asked for with `open_through` is here: the tree has its headers now, and its parser the text.
    pub fn arrived(&mut self) {
        self.engine.new_task();
        self.hook("arrived", &[]);
    }

    /// The user leaves the page, but the page engine wants to keep it for Back (instead of `leave`): the page is told, then
    /// stands still until `thaw`: no timer of it is due, and answers given to it wait. False = it cannot be kept (it talks to
    /// a server or to another window, or its site does not want it, `no-store`): nothing has happened, call `leave`.
    pub fn freeze(&mut self) -> bool {
        self.engine.new_task();
        let kept = self.hook("freeze", &[]) == V::Bool(true);
        self.settle();
        kept
    }

    /// The user has come back to a page kept with `freeze`: it goes on as it was.
    pub fn thaw(&mut self) {
        self.engine.new_task();
        self.hook("thaw", &[]);
        self.settle();
    }

    /// The user's Back / Forward. False = the entry belongs to another document, the browser has to load it.
    pub fn go(&mut self, delta: i32) -> bool {
        self.engine.new_task();
        let r = self.hook("go", &[V::Number(delta as f64)]) == V::Bool(true);
        self.settle();
        r
    }

    /// Before the page is left: false = the page asks the user to confirm (`beforeunload`).
    pub fn may_leave(&mut self) -> bool {
        self.engine.new_task();
        self.hook("leave", &[V::Bool(false)]) != V::Bool(false)
    }

    /// The page is left now (`pagehide`, `unload`).
    pub fn leave(&mut self) {
        self.engine.new_task();
        self.hook("leave", &[V::Bool(true)]);
    }

    // ---- the user: `target` is the element under the pointer (`Pagina::hit_test`)

    /// The next events of the mouse come from a pen on a drawing board: how hard it is pressed (0–1), how it leans (degrees,
    /// -90…90; to the right, towards the user). `None` = the mouse again. Pages that draw ask for both (`pointerType`, `pressure`).
    pub fn pen(&mut self, pen: Option<(f64, f64, f64)>) {
        let (pressure, x, y) = pen.unwrap_or_default();
        self.hook("pen", &[V::Bool(pen.is_some()), V::Number(pressure), V::Number(x), V::Number(y)]);
    }

    /// `kind` = "move", "down" or "up"; `button` = 0 left, 1 middle, 2 right. False = the page does not want the browser to do
    /// what it would do here: at "up" of the right button its menu, at "down" the choosing of text or the rolling with the
    /// middle button.
    pub fn mouse(&mut self, kind: &str, target: Option<Node>, x: f64, y: f64, button: u8) -> bool {
        self.engine.new_task();
        let r = self.hook("mouse", &[s(kind), some(target), V::Number(x), V::Number(y), V::Number(button as f64)]);
        self.settle();
        r != V::Bool(false)
    }

    /// The mouse has moved by so much while it is caught (`Pagina::catch_mouse`).
    pub fn mouse_by(&mut self, dx: f64, dy: f64) {
        self.engine.new_task();
        self.hook("mouseBy", &[V::Number(dx), V::Number(dy)]);
        self.settle();
    }

    /// `Pagina::place` has something (else) to say.
    pub fn place_changed(&mut self) {
        self.engine.new_task();
        self.hook("placeChanged", &[]);
        self.settle();
    }

    /// The user has answered in the window of `Pagina::ask_account`.
    pub fn account_answer(&mut self, answer: AccountAnswer) {
        let (what, i) = match answer {
            AccountAnswer::No => ("cancel", 0),
            AccountAnswer::This(i) => ("account", i),
            AccountAnswer::LogIn(i) => ("enter", i),
            AccountAnswer::More => ("more", 0),
        };
        self.engine.new_task();
        self.hook("account", &[s(what), V::Number(i as f64)]);
        self.settle();
    }

    /// The answers of `Pagina::permission` are others now.
    pub fn permissions_changed(&mut self) {
        self.engine.new_task();
        self.hook("permissions", &[]);
        self.settle();
    }

    /// The browser has taken the mouse back (another window, a message of the system).
    pub fn mouse_lost(&mut self) {
        self.engine.new_task();
        self.hook("giveBack", &[s("mouse")]);
        self.settle();
    }

    /// The user left the whole screen by something else than the Escape key (which is given to `key` as always).
    pub fn leave_fullscreen(&mut self) {
        self.engine.new_task();
        self.hook("giveBack", &[s("screen")]);
        self.settle();
    }

    /// `kind` = "start", "move", "end" or "cancel"; `id` = the finger. False = the page does not want scrolling.
    pub fn touch(&mut self, kind: &str, target: Option<Node>, x: f64, y: f64, id: u32) -> bool {
        self.engine.new_task();
        let r = self.hook("touch", &[s(kind), some(target), V::Number(x), V::Number(y), V::Number(id as f64)]);
        self.settle();
        r != V::Bool(false)
    }

    /// False = the page does not want scrolling.
    pub fn wheel(&mut self, target: Option<Node>, x: f64, y: f64, dx: f64, dy: f64) -> bool {
        self.engine.new_task();
        let r = self.hook("wheel", &[some(target), V::Number(x), V::Number(y), V::Number(dx), V::Number(dy)]);
        self.settle();
        r != V::Bool(false)
    }

    /// After [`Page::wheel`] said yes, for a host that does not choose itself: the bridge moves the box that the wheel scrolls
    /// (the nearest one around the target that the user may scroll and that can still move that way, then the window, then the
    /// page around the frame), with its `scroll` and `scrollend` events.
    pub fn wheel_scroll(&mut self, target: Option<Node>, dx: f64, dy: f64) {
        self.engine.new_task();
        self.hook("wheelScroll", &[some(target), V::Number(dx), V::Number(dy)]);
        self.settle();
    }

    /// The user (not a script) scrolled the page (`None`) or a box in it: the `scroll` events.
    pub fn scrolled(&mut self, el: Option<Node>) {
        self.engine.new_task();
        self.hook("scrolled", &[some(el)]);
        self.settle();
    }

    /// The window has another size (`Pagina::viewport`): `resize` and the media queries.
    pub fn resized(&mut self) {
        self.engine.new_task();
        self.hook("resized", &[]);
        self.settle();
    }

    /// `down` / up of a key; `key` and `code` as in UI Events ("a", "Enter"; "KeyA", "Enter").
    /// False = the page has used it (a letter in a field, a script that stopped it): the browser does not scroll with it, nor take it
    /// for a shortcut of its own.
    pub fn key(&mut self, down: bool, key: &str, code: &str) -> bool {
        self.engine.new_task();
        let r = self.hook("key", &[s(if down { "down" } else { "up" }), s(key), s(code)]);
        self.settle();
        r != V::Bool(false)
    }

    /// Text that does not come key by key: from a board of emojis, from speech, from a way of writing with several keys for one sign. It is
    /// written where the caret is. False = there is no place to write, or the page did not want it.
    pub fn write_text(&mut self, text: &str) -> bool {
        self.engine.new_task();
        let r = self.hook("text", &[s(text)]);
        self.settle();
        r == V::Bool(true)
    }

    /// What is selected now, or where the caret stands, in the document (or frame) that has the keys: for you to paint.
    pub fn selected(&mut self) -> Option<Selected> {
        self.engine.new_task();
        let V::String(t) = self.hook("selected", &[]) else { return None };
        let l: Vec<u32> = t.split(' ').filter_map(|x| x.parse().ok()).collect();
        let &[field, a, i, b, j, backward, editable] = &l[..] else { return None };
        Some(Selected { field: field == 1, start: (a as Node, i), end: (b as Node, j), backward: backward == 1, editable: editable == 1 })
    }

    /// What a field of a date or an hour (`<input type=date>`, `time`, `datetime-local`, `month`, `week`) shows, in the user's
    /// language, also while only a part of it is written ("14.ll.aaaa"), and the place in this text (UTF-16 units, from, to) of the part
    /// in which the keys write, to be painted as selected (0, 0 = none). `None` = it is not such a field.
    pub fn date_shown(&mut self, el: Node) -> Option<(String, usize, usize)> {
        let V::String(t) = self.hook("whenShown", &[V::Number(f64::from(el))]) else { return None };
        let mut l = t.rsplitn(3, '\n');
        let (b, a) = (l.next()?.parse().ok()?, l.next()?.parse().ok()?);
        Some((l.next()?.into(), a, b))
    }

    /// What the user has written and chosen in the fields of the page, as a text to be put by its entry in your history when the page is
    /// left (not passwords, not what the page asks to be forgotten; "" = nothing). See `fields_back`.
    pub fn fields_kept(&mut self) -> String {
        match self.hook("fieldsNow", &[]) {
            V::String(t) => t,
            _ => String::new(),
        }
    }

    /// The user came Back or Forward to a page that has to be read anew: call it with what `fields_kept` gave, before `load`.
    pub fn fields_back(&mut self, kept: &str) {
        if !kept.is_empty() {
            self.hook("fieldsBack", &[s(kept)]);
        }
    }

    // ---- what is told to somebody who does not see the page (93-aude.js)

    /// The page as a reader for the blind needs it: what each thing is ("button", "heading"), its name, its states. First the one asked
    /// for (`None` = the whole page), then, with `deep`, everything inside it, in the order of reading. Empty = it is not there for
    /// anybody, or it is nothing by itself (a box around other things). It is worked out anew at every call: ask for the whole page
    /// once, then only for what has the focus or has changed.
    pub fn heard(&mut self, from: Option<Node>, deep: bool) -> Vec<Heard> {
        self.engine.new_task();
        let V::String(t) = self.hook("heard", &[some(from), V::Bool(deep)]) else { return Vec::new() };
        if t.is_empty() {
            return Vec::new();
        }
        t.split('\u{1}')
            .filter_map(|line| {
                let mut p = line.split('\u{2}');
                let mut next = || p.next().unwrap_or("");
                let (node, parent) = (next().parse().ok()?, next().parse().ok());
                let (role, name, description) = (next().into(), next().into(), next().into());
                let mut l = next().split('\u{3}');
                let states = core::iter::from_fn(|| Some((l.next().filter(|k| !k.is_empty())?.into(), l.next()?.into()))).collect();
                let children = next().split(' ').filter_map(|n| n.parse().ok()).collect();
                Some(Heard { node, parent, role, name, description, states, children })
            })
            .collect()
    }

    /// What the page says by itself since the last time: a message that has come, "saved", an error (`aria-live`, `role=alert`,
    /// `ariaNotify`). `true` = now, over what is being read; `false` = when there is silence. Ask only while somebody listens
    /// (before each frame is enough); the first answer is empty or nearly so: from then on the page is followed.
    pub fn news(&mut self) -> Vec<(String, bool)> {
        self.engine.new_task();
        let V::String(t) = self.hook("news", &[]) else { return Vec::new() };
        t.split('\u{1}').filter(|l| l.len() > 1).map(|l| (l[1..].into(), l.starts_with('!'))).collect()
    }

    // ---- what the user gives (95-raspunsuri.js)

    /// What came of `Pagina::open_picker` for files: those chosen (a folder: its files, with their `path`), or `None` = he has
    /// changed his mind. Also without having been asked, for a field of files.
    pub fn chose_files(&mut self, el: Node, files: Option<Vec<GivenFile>>) {
        self.engine.new_task();
        let l = files.map_or(V::Null, given);
        self.hook("files", &[V::Number(el as f64), l]);
        self.settle();
    }

    /// A value chosen in a calendar, on a board of colours …: the text that the field would have ("2026-12-18", "#ff8000").
    /// `done` = false while he still moves over the colours (the page hears `input` only), true at the end (`change` too).
    pub fn chose_value(&mut self, el: Node, value: &str, done: bool) {
        self.engine.new_task();
        self.hook("value", &[V::Number(el as f64), s(value), V::Bool(done)]);
        self.settle();
    }

    /// The `<option>`s chosen in a `<select>`: one, or all that are chosen now when it takes several.
    pub fn chose_options(&mut self, el: Node, options: &[Node]) {
        self.engine.new_task();
        self.hook("lines", &[V::Number(el as f64), list(options.to_vec())]);
        self.settle();
    }

    /// The list, the calendar or the board opened by `Pagina::open_picker` is closed without a choice (`:open` is over). The page
    /// finds out by itself when something is chosen, when the user presses elsewhere or when the field loses the focus.
    pub fn picker_closed(&mut self) {
        self.engine.new_task();
        self.hook("unpicked", &[]);
        self.settle();
    }

    /// Files from another program are held over the page; `types` = their MIME types, as far as known (one for each). True = the
    /// page would take them: show it with the pointer. `target` as for `mouse`; ask again at every move.
    pub fn drag_over(&mut self, target: Option<Node>, x: f64, y: f64, types: &[&str]) -> bool {
        self.engine.new_task();
        let r = self.hook("dragOver", &[some(target), V::Number(x), V::Number(y), V::List(types.iter().map(|t| s(t)).collect())]);
        self.settle();
        r == V::Bool(true)
    }

    /// They have left the page again, or the user has given it up.
    pub fn drag_out(&mut self) {
        self.engine.new_task();
        self.hook("dragOut", &[]);
        self.settle();
    }

    /// They were let go here. False = the page did not want them.
    pub fn drop_files(&mut self, target: Option<Node>, x: f64, y: f64, files: Vec<GivenFile>) -> bool {
        self.engine.new_task();
        let r = self.hook("dropFiles", &[some(target), V::Number(x), V::Number(y), given(files)]);
        self.settle();
        r == V::Bool(true)
    }

    /// The user pressed a notice shown by `Pagina::notify` (the same origin, title and tag), one of its buttons (`action`, "" = the notice
    /// itself), or closed it (`closed`). False = this page knows nothing of it.
    pub fn notice(&mut self, origin: &str, title: &str, tag: &str, action: &str, closed: bool) -> bool {
        self.engine.new_task();
        let r = self.hook("notice", &[s(origin), s(title), s(tag), s(if closed { "close" } else { "click" }), s(action)]);
        self.settle();
        r == V::Bool(true)
    }

    /// The user presses a button of the controls that you draw for a film or a sound (`controls`): "play", "pause", "seek" (to `n` seconds),
    /// "volume" (0 … 1), "mute" (1 = silent), "rate". Whether it goes on, its time and loudness: `Pagina::media_state`.
    pub fn film(&mut self, el: Node, what: &str, n: f64) {
        self.engine.new_task();
        self.hook("film", &[V::Number(el as f64), s(what), V::Number(n)]);
        self.settle();
    }

    /// A key of the keyboard for music, or a button of the system: "play", "pause", "stop", "nexttrack", "previoustrack", "seekforward",
    /// "seekbackward" (by `n` seconds, 0 = the usual), "seekto". False = nothing here plays.
    pub fn music_key(&mut self, action: &str, n: f64) -> bool {
        self.engine.new_task();
        let r = self.hook("musicKey", &[s(action), V::Number(n)]);
        self.settle();
        r == V::Bool(true)
    }

    /// The machine has lost the network (`false`), or has it again: `navigator.onLine`, `online`, `offline`. At the beginning: it has it.
    pub fn online(&mut self, on: bool) {
        self.engine.new_task();
        self.hook("online", &[V::Bool(on)]);
        self.settle();
    }

    /// The small window of a film has another size now, or (0, 0) the user has closed it.
    pub fn small_window(&mut self, width: f64, height: f64) {
        self.engine.new_task();
        self.hook("small", &[V::Number(width), V::Number(height)]);
        self.settle();
    }

    /// The user prints the page himself: `true` before it is laid out for the paper, `false` after. (Around `Pagina::print`, which
    /// a script asks for, the page hears it by itself.)
    pub fn on_paper(&mut self, on: bool) {
        self.engine.new_task();
        self.hook("paper", &[V::Bool(on)]);
        self.settle();
    }

    /// The person has taken a colour with the eyedropper that a page opened (`Pagina::open_eyedropper`), as red, green, blue
    /// in sRGB; `None` = he gave up (Esc). After this the eyedropper counts as closed.
    pub fn colour_picked(&mut self, id: u32, colour: Option<[u8; 3]>) {
        self.engine.new_task();
        let c = colour.map_or(V::Null, |[r, g, b]| V::String(format!("#{r:02x}{g:02x}{b:02x}")));
        self.hook("dropper", &[V::Number(id as f64), c]);
        self.settle();
    }

    /// The user has closed a tab that a script had opened (`Pagina::open_tab`).
    pub fn tab_closed(&mut self, tab: u32) {
        self.engine.new_task();
        self.hook("tabClosed", &[V::Number(tab as f64)]);
        self.settle();
    }

    /// The user sees the page now, or (`false`) he does not: another tab is in front, the window is small or covered. `tab` = 0 for the
    /// page itself, else the number of the tab that it has opened (`Pagina::open_tab`); `u32::MAX` = the tab that is in front. Pages stop their films and animations;
    /// callbacks of `requestAnimationFrame` wait until it is seen again. A new page counts as seen.
    pub fn visible(&mut self, tab: u32, on: bool) {
        self.engine.new_task();
        self.hook("visible", &[V::Number(tab as f64), V::Bool(on)]);
        self.settle();
    }

    /// The window of the browser has the keys now, or (`false`) it does not: the user is in another program, or in the line of
    /// addresses. The page hears `blur` / `focus`, `document.hasFocus()` follows, and no key counts as held. A new page counts as
    /// having them; a key or a press of the mouse given to it brings them back.
    pub fn window_has_keys(&mut self, on: bool) {
        self.engine.new_task();
        self.hook("windowHas", &[V::Bool(on)]);
        self.settle();
    }

    /// How the reading aloud of a text goes (`Pagina::say`, with its number): `what` = "start", "boundary" (a word begins at `index`,
    /// `length` long, in UTF-16 units), "end", or "error".
    pub fn said(&mut self, id: u32, what: &str, index: u32, length: u32) {
        self.engine.new_task();
        self.hook("said", &[V::Number(id as f64), s(what), V::Number(index as f64), V::Number(length as f64)]);
        self.settle();
    }

    /// `Pagina::voices` gives others now.
    pub fn voices_changed(&mut self) {
        self.engine.new_task();
        self.hook("voicesChanged", &[]);
        self.settle();
    }

    /// The Tab key has come into the page from what is around it (after `Pagina::focus_leaves` said `true`): the focus goes to its
    /// first element, or with `back` (Shift+Tab) to its last one.
    pub fn focus_comes(&mut self, back: bool) {
        self.engine.new_task();
        self.hook("comeIn", &[V::Bool(back)]);
        self.settle();
    }

    /// For the test runner only: test pages may ask for input through `__intrare`.
    pub fn enable_test_input(&mut self) {
        self.hook("testInput", &[]);
    }

    /// Runs one timer (or animation frame) that is due; false = nothing to do now.
    pub fn run_timer(&mut self) -> bool {
        self.engine.new_task();
        let ran = self.hook("runTimer", &[]) == V::Bool(true);
        self.settle();
        ran
    }

    /// The `<video>` elements whose film we play ourselves (the page engine did not know its file, `Pagina::open_media`) and
    /// whose picture has changed since the last time this was asked; then [`Page::film_picture`] gives it.
    pub fn films_changed(&mut self) -> Vec<Node> {
        let b = self.engine().host_mut();
        let now = b.page.now_ms();
        let mut out = Vec::new();
        for (&el, f) in b.own.iter_mut() {
            if let Some(i) = f.frame_at(f.now(now)) {
                f.show(i);
                if f.shown.is_some() && f.told != f.shown {
                    out.push(el);
                }
            }
        }
        out
    }

    /// The picture that our own film of this element shows now: width, height, red, green, blue, alpha (255) per pixel.
    /// `None` = it is not ours, or has no picture (yet). Draw it as you draw the pictures of `<img>` (`object-fit` …).
    pub fn film_picture(&mut self, el: Node) -> Option<(u32, u32, &[[u8; 4]])> {
        let b = self.engine().host_mut();
        let now = b.page.now_ms();
        let f = b.own.get_mut(&el)?;
        let i = f.frame_at(f.now(now))?;
        f.show(i);
        f.told = f.shown;
        (f.size.0 > 0 && f.rgba.len() == f.size.0 as usize * f.size.1 as usize).then_some((f.size.0, f.size.1, f.rgba.as_slice()))
    }

    /// The canvases (`<canvas>`) whose pixels have changed since the last time this was asked.
    pub fn canvases_changed(&mut self) -> Vec<Node> {
        let b = self.engine().host_mut();
        let Bridge { drawings, shown, page, .. } = b;
        shown.retain(|el, _| page.local_name(*el) == "canvas");
        let Drawings { canvases, gls, .. } = drawings;
        shown.iter().filter(|(_, id)| canvases.get_mut(id).is_some_and(|c| core::mem::take(&mut c.changed)) || gls.get(id).is_some_and(|g| g.is_fresh())).map(|(el, _)| *el).collect()
    }

    /// What is drawn on a canvas now: width, height, and for each pixel red, green, blue, alpha (the colours multiplied by
    /// the alpha). `None` = nothing has been drawn on it.
    pub fn canvas(&mut self, el: Node) -> Option<(u32, u32, &[[u8; 4]])> {
        let b = self.engine().host_mut();
        let n = *b.shown.get(&el)?;
        b.drawings.refresh(n);
        if let Some(g) = b.drawings.gls.get_mut(&n) {
            g.was_shown();
        }
        let p = &b.drawings.canvases.get(&n)?.picture;
        Some((p.w, p.h, &p.px))
    }

    /// May the page be drawn? `false` while it waits for the styles and scripts that its first picture needs (at most ten
    /// seconds); ask again at the next frame.
    pub fn may_paint(&mut self) -> bool {
        self.hook("mayPaint", &[V::Null]) != V::Bool(false)
    }

    /// Call it just before you draw a frame: the transitions and animations of CSS that the last changes start begin now, so
    /// that this frame shows their first moment (only if `Pagina::css_motion` answers).
    pub fn before_paint(&mut self) {
        self.hook("settle", &[]);
    }

    /// The page has been drawn; `content` = with some text or picture in it. Only the first times count (`performance`).
    pub fn painted(&mut self, content: bool) {
        self.hook("painted", &[V::Bool(content)]);
    }

    /// A transition or an animation of a style sheet has come to this point (only for a page engine that runs them itself:
    /// `Pagina::css_motion` gives `None`). `kind` = `transitionrun`, `transitionstart`, `transitionend`,
    /// `transitioncancel`, `animationstart`, `animationiteration`, `animationend`, `animationcancel`; `name` = the property
    /// or the animation; `elapsed` in seconds, without the delay; `pseudo` = "" or `::before`…
    pub fn css_motion(&mut self, el: Node, kind: &str, name: &str, elapsed: f64, pseudo: &str) {
        self.hook("cssMotion", &[V::Number(f64::from(el)), V::String(kind.into()), V::String(name.into()), V::Number(elapsed), V::String(pseudo.into())]);
    }

    /// Milliseconds until the next timer; `None` = no timer is waiting.
    pub fn next_timer(&mut self) -> Option<f64> {
        if self.loader.more {
            return Some(0.0);
        }
        match self.hook("nextTimer", &[]) {
            V::Number(n) => Some(n),
            _ => None,
        }
    }
}

/// A selector as it is written back, or null when it is wrong: (its text, is it in another rule, is nothing forgiven, is the
/// page in HTML, then the names of the sheet and their addresses).
#[inline(never)]
fn selector_text(a: &[V]) -> V {
    let mut spaces = selectors::Namespaces { small: flag(a, 4), ..Default::default() };
    for i in (5..a.len()).step_by(2) {
        if text(a, i).is_empty() { spaces.default = Some(text(a, i + 1).into()) } else { spaces.named.push((text(a, i).into(), text(a, i + 1).into())) }
    }
    selectors::read(text(a, 1), &spaces, flag(a, 2), flag(a, 3)).map_or(V::Null, |l| V::String(l.text().into()))
}
/// What is known of a language, for `Intl` (85-intl.js). Apart, or it would slow down every call that passes by it.
#[inline(never)]
fn cldr(language: &str) -> V {
    include_str!("cldr.txt").lines().find_map(|l| l.strip_prefix(language)?.strip_prefix('\t')).map_or(V::Null, s)
}

/// The whole prelude as one script (public for the tests: `tests/pagina.rs`, the prelude read on skips).
#[doc(hidden)]
pub fn prelude() -> String {
    let mut t = String::from("(function (newRealm, gazda, X, frame) { 'use strict';\n");
    for part in PRELUDE {
        t.push_str(part);
        t.push('\n');
    }
    t.push_str("return win; })\n");
    t
}

pub(crate) fn describe(e: &JsError) -> String {
    match e {
        JsError::Syntax(m) => format!("SyntaxError: {m}"),
        JsError::Thrown { name, message } if name.is_empty() => message.clone(),
        JsError::Thrown { name, message } => format!("{name}: {message}"),
        JsError::Unsupported(m) => format!("unsupported: {m}"),
        JsError::StepBudget => "the script ran for too long".into(),
        JsError::CallDepth => "RangeError: too much recursion".into(),
        JsError::OutOfMemory => "out of memory".into(),
    }
}
