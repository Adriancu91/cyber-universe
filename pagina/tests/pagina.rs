//! Our own tests of the bridge: small pages, what they log, and that nothing a page does can bring the engine down.

use cyber_pagina::arbore::Arbore;
use cyber_pagina::{GivenFile, Opened, Navigation, Limits, Node, Page, Pagina, Request, Resource, Response, Selected, SocketEvent};
use std::cell::Cell;

// (Each test has its own clock.)
thread_local!(static CLOCK: Cell<u64> = const { Cell::new(1_000_000) });

fn now() -> f64 {
    CLOCK.get() as f64
}

fn pass(ms: u64) {
    CLOCK.set(CLOCK.get() + ms);
}

fn load(url: &str) -> Option<Resource> {
    let body = match url {
        "https://exemplu.ro/a.js" => "console.log('a.js', document.currentScript.src)",
        "https://exemplu.ro/cadru.html" => "<p id=p>cadru<script>parent.postMessage([1, {x: 2}], '*')</script>",
        "https://exemplu.ro/campuri.html" => "<input name=a><input name=n autocomplete=off><textarea name=b></textarea><input type=password name=p><input type=checkbox name=c checked><select name=s><option>1<option>2</select>",
        "https://alt.ro/cadru.html" => "<script>try { parent.document } catch (e) { parent.postMessage(e.name, '*') }</script>",
        _ => return None,
    };
    Some(Resource { url: String::new(), content_type: if url.ends_with(".js") { "text/javascript" } else { "text/html" }.into(), body: body.into() })
}

fn open(html: &str) -> Page<Arbore> {
    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/pagina.html".into();
    tree.world.now_ms = Some(now);
    tree.world.load = Some(load);
    tree.open(html);
    let mut p = Page::new(tree, Limits { max_steps: 20_000_000, ..Limits::default() }).expect("the prelude runs");
    p.load();
    p
}

/// What the frames of a sandbox may and may not do, and the pages made from `blob:` addresses.
#[test]
fn sandboxed_frames_and_blob_addresses() {
    let mut p = open("<script>onmessage = e => console.log(e.data)</script>\
        <iframe sandbox srcdoc=\"<script>parent.postMessage('a1', '*')</script>\"></iframe>\
        <iframe sandbox='allow-scripts' srcdoc=\"<script>let r = []; for (const f of [() => parent.document, () => localStorage, () => document.cookie]) try { f(); r.push('?') } catch (e) { r.push(e.name) } parent.postMessage(r.join(), '*')</script>\"></iframe>\
        <iframe sandbox='allow-scripts allow-same-origin' srcdoc=\"<script>parent.postMessage(typeof parent.document, '*')</script>\"></iframe>\
        <script>const u = t => URL.createObjectURL(new Blob([t], {type: 'text/html'}));\
        const s = document.createElement('script'); s.src = u('console.log(\"blob script\")'); document.head.append(s);\
        const f = document.createElement('iframe'); f.src = u('<p id=x>cadru'); f.onload = () => console.log(f.contentDocument.getElementById('x').textContent); document.body.append(f);\
        URL.revokeObjectURL(s.src);\
        const d = document.createElement('script'); d.src = 'data:text/javascript;base64,' + btoa('console.log(\"data script\")'); document.head.append(d);</script>");
    let mut l = lines(&mut p);
    l.sort();
    assert_eq!(l, ["SecurityError,SecurityError,SecurityError", "blob script", "cadru", "data script", "object"]);
}

/// Runs the timers (the clock jumps) and gives back what was logged.
fn lines(p: &mut Page<Arbore>) -> Vec<String> {
    for _ in 0..1000 {
        match p.next_timer() {
            Some(ms) => {
                pass(ms.ceil() as u64);
                p.run_timer();
            }
            None => break,
        }
    }
    p.page_mut().world.lines.drain(..).collect()
}

/// Tests share the stack needs of the parser (deep recursion is limited, but not small).
fn run(f: fn()) {
    std::thread::Builder::new().stack_size(256 << 20).spawn(f).unwrap().join().unwrap();
}

fn by_id(p: &Page<Arbore>, id: &str) -> Node {
    let t = p.page();
    let mut n = Some(t.document());
    while let Some(x) = n {
        if cyber_pagina::tree::attr(t, x, "id") == Some(id) {
            return x;
        }
        n = cyber_pagina::tree::next_in_tree(t, x, t.document());
    }
    panic!("no element {id}")
}

#[test]
fn nodes_and_selectors() {
    run(|| {
        let mut p = open(
            "<!doctype html><title> Un  titlu </title><ul id=l><li class='a b'>unu<li>doi</ul><script>
            const l = document.getElementById('l'), n = document.createElement('LI');
            n.textContent = '<3'; l.append(n, 'text'); l.firstElementChild.classList.toggle('b');
            console.log(document.title, l.children.length, l.innerHTML);
            console.log(document.querySelector('ul > li:nth-child(2)').textContent, document.querySelectorAll('li:not(.a)').length);
            try { document.querySelector('li[') } catch (e) { console.log(e.name) }
            try { l.appendChild(document.body) } catch (e) { console.log(e.name, e instanceof DOMException, e instanceof Error) }</script>",
        );
        let out = lines(&mut p);
        assert_eq!(out[0], "Un titlu 3 <li class=\"a\">unu</li><li>doi</li><li>&lt;3</li>text");
        assert_eq!(out[1..], ["doi 2", "SyntaxError", "HierarchyRequestError true true"]);
    });
}

#[test]
fn scripts_run_in_order() {
    run(|| {
        let mut p = open(
            "<script>console.log(1, document.readyState); document.addEventListener('DOMContentLoaded', () => console.log('dcl'));
            onload = () => console.log('load', document.readyState); Promise.resolve().then(() => console.log('job'))</script>
            <script src=a.js></script><script defer src=a.js></script><script>console.log(2); setTimeout(() => console.log('timer'))</script>
            <script>throw new TypeError('rau')</script><script>onerror = (m) => { console.log('prins', m); return true }; nu_exista()</script>",
        );
        let a = "a.js https://exemplu.ro/a.js";
        assert_eq!(
            lines(&mut p),
            ["1 loading", "job", a, "2", "Uncaught TypeError: rau", "prins Uncaught ReferenceError: nu_exista is not defined", a, "dcl", "timer", "load complete"]
        );
    });
}

#[test]
fn user_input() {
    run(|| {
        let mut p = open(
            "<form id=f><label id=e for=c>bifa</label><input type=checkbox id=c><input id=t name=t><button id=b>ok</button></form><script>
            c.onchange = () => console.log('change', c.checked); f.onsubmit = (e) => { e.preventDefault(); console.log('submit', new FormData(f).get('t')) };
            t.addEventListener('input', (e) => console.log(e.inputType, t.value)); t.addEventListener('change', () => console.log('schimbat'));</script>",
        );
        for id in ["e", "t"] {
            let n = Some(by_id(&p, id));
            for k in ["move", "down", "up"] {
                p.mouse(k, n, 1.0, 1.0, 0);
            }
        }
        for k in ["a", "b", "Backspace", "Enter"] {
            p.key(true, k, "");
            p.key(false, k, "");
        }
        assert_eq!(lines(&mut p), ["change true", "insertText a", "insertText ab", "deleteContentBackward a", "schimbat", "submit a"]);
    });
}

#[test]
fn frames_are_separate() {
    run(|| {
        let mut p = open(
            "<script>onmessage = (e) => console.log(JSON.stringify(e.data), e.origin)</script><iframe id=a src=cadru.html></iframe><iframe id=b src=https://alt.ro/cadru.html></iframe>
            <script>onload = () => { console.log(a.contentDocument.getElementById('p').firstChild.data, a.contentWindow.Array === Array, b.contentDocument);
            try { b.contentWindow.document } catch (e) { console.log(e.name) } }</script>",
        );
        assert_eq!(
            lines(&mut p),
            // (`load` is a task: the messages sent before it come first.)
            ["[1,{\"x\":2}] https://exemplu.ro", "\"SecurityError\" https://alt.ro", "cadru false null", "SecurityError"]
        );
    });
}

#[test]
fn fetch_and_cors() {
    run(|| {
        let mut p = open(
            "<script>const t = (u, o) => fetch(u, o).then((r) => r.text()).then((x) => console.log(u, x), (e) => console.log(u, e.name));
            t('/a'); t('https://alt.ro/nu'); t('https://alt.ro/da'); t('/muta', { method: 'POST', body: 'x' })</script>",
        );
        let reply = |status, h: &[(&str, &str)], body: &str| Response {
            status,
            status_text: String::new(),
            headers: h.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            body: body.into(),
        };
        loop {
            let asked: Vec<Request> = p.page_mut().world.requests.drain(..).collect();
            if asked.is_empty() {
                break;
            }
            for r in asked {
                let a = match r.url.as_str() {
                    "https://alt.ro/da" => reply(200, &[("Access-Control-Allow-Origin", "*")], "voie"),
                    "https://exemplu.ro/muta" => reply(302, &[("Location", "/b")], ""),
                    u => reply(200, &[], &format!("{} {u}", r.method)),
                };
                p.response(r.id, Ok(a));
            }
        }
        let mut out = lines(&mut p);
        out.sort();
        assert_eq!(out, ["/a GET https://exemplu.ro/a", "/muta GET https://exemplu.ro/b", "https://alt.ro/da voie", "https://alt.ro/nu TypeError"]);
    });
}

#[test]
fn addresses() {
    for (r, b, want) in [
        ("../x?q#h", "http://A.ro:80/p/q/r", Some("http://a.ro/p/x?q#h")),
        ("//b.ro", "https://a.ro/", Some("https://b.ro/")),
        ("http://0x7f.1/", "about:blank", Some("http://127.0.0.1/")),
        ("http://[1:0:0:2::3]/", "about:blank", Some("http://[1:0:0:2::3]/")),
        ("http://ț.ro", "about:blank", Some("http://xn--0la.ro/")),
        ("http://a b/", "about:blank", None),
        ("x", "mailto:a@b", None),
    ] {
        assert_eq!(cyber_pagina::url::resolve(r, b).as_deref(), want, "{r} against {b}");
    }
}

/// Broken markup, deep trees, endless scripts and recursion: an error in the log, never a panic.
#[test]
fn nothing_brings_it_down() {
    run(|| {
        let deep = "<div>".repeat(20_000);
        for html in [
            "<script>while (true);</script><script>console.log('viu')</script>",
            "<script>function f() { f() } f()</script><script>console.log('viu')</script>",
            "<script>let d = document.body ?? document.documentElement; for (let i = 0; i < 5000; i++) d = d.appendChild(document.createElement('p')); d = document.cloneNode(true).textContent</script><script>console.log('viu')</script>",
            "<script>addEventListener('x', () => dispatchEvent(new Event('x'))); dispatchEvent(new Event('x'))</script><script>console.log('viu')</script>",
            "<script>const o = new MutationObserver(() => {}); o.observe(document, { subtree: true, childList: true }); document.documentElement.innerHTML = '<table><td><svg><p></table>&#x110000;&#0;'; console.log('viu')</script>",
            "<script>try { new DOMParser().parseFromString('<a><b></a>', 'text/xml').querySelector(':is(,x,[)') } catch {} console.log('viu')</script>",
            "<!doctype <html><script><!--\n</scr</script><table><tr><select><option></table></b></i><!-- <script>console.log('nu')</script>",
            deep.as_str(),
        ] {
            let mut p = open(html);
            let out = lines(&mut p);
            assert!(!html.contains("viu") || out.iter().any(|l| l == "viu"), "{html:.80}: {out:?}");
        }
    });
}

#[test]
fn leaving_and_history() {
    run(|| {
        let mut p = open(
            "<a id=a href='#sus'>x</a><a id=b href='/alt?x=1' target=_blank>y</a><form id=f method=post action=/trimite><input name=n value='a b'><input id=r name=r required><button id=g>ok</button></form><script>
            onpopstate = (e) => console.log('pop', JSON.stringify(e.state), location.pathname); onhashchange = (e) => console.log(location.hash, document.querySelector(':target'));
            r.oninvalid = () => console.log(r.validity.valueMissing, r.validationMessage);
            history.pushState({ k: 1 }, '', '/unu'); history.pushState(null, '', 'doi'); console.log(history.length, location.href);
            try { history.pushState(null, '', 'https://alt.ro/') } catch (e) { console.log(e.name) }
            document.cookie = 'c=1; path=/'; document.cookie = 'd=2; domain=alt.ro'; console.log(document.cookie)</script>",
        );
        let click = |p: &mut Page<Arbore>, id: &str| {
            let n = Some(by_id(p, id));
            for k in ["move", "down", "up"] {
                p.mouse(k, n, 1.0, 1.0, 0);
            }
        };
        assert_eq!(lines(&mut p), ["3 https://exemplu.ro/doi", "SecurityError", "c=1"]);
        assert!(p.go(-1));
        assert!(!p.go(-5));
        click(&mut p, "a");
        click(&mut p, "g");
        assert_eq!(lines(&mut p), ["pop {\"k\":1} /unu", "pop null /unu", "true Completează acest câmp.", "#sus null"]);
        p.key(true, "z", "KeyZ");
        click(&mut p, "b");
        click(&mut p, "g");
        // (A form is sent in a task of its own.)
        lines(&mut p);
        let n = &p.page().world.navigations;
        assert_eq!((n.len(), n[0].url.as_str(), n[0].new_window, n[0].by_user), (2, "https://exemplu.ro/alt?x=1", true, true));
        assert_eq!((n[1].method.as_str(), n[1].url.as_str(), n[1].body.as_deref()), ("POST", "https://exemplu.ro/trimite", Some(&b"n=a+b&r=z"[..])));
        assert!(p.may_leave());
    });
}

#[test]
fn romanian_numbers_and_dates() {
    run(|| {
        let mut p = open(
            "<script>const d = new Date(Date.UTC(2026, 11, 5, 19, 7, 9)), z = { timeZone: 'Europe/Bucharest' };
            console.log((1234567.891).toLocaleString('ro-RO'), (0.1256).toLocaleString('ro-RO', { style: 'percent', maximumFractionDigits: 1 }), (1.005).toLocaleString('en-US', { maximumFractionDigits: 2 }));
            console.log(new Intl.NumberFormat('ro-RO', { style: 'currency', currency: 'RON' }).format(1999.5), new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' }).format(-1999.5));
            console.log(new Intl.NumberFormat('en', { notation: 'compact' }).format(1234567), Intl.NumberFormat('ro', { minimumFractionDigits: 2 }).format(7));
            console.log(d.toLocaleString('ro-RO', z)); console.log(d.toLocaleDateString('ro-RO', { ...z, dateStyle: 'full' }));
            console.log(new Intl.DateTimeFormat('en-US', { ...z, dateStyle: 'medium', timeStyle: 'short' }).format(d));
            console.log(new Intl.DateTimeFormat('ro', { ...z, month: 'long', day: 'numeric' }).format(d), new Intl.DateTimeFormat('ro', z).formatToParts(d).length);
            console.log(new Intl.RelativeTimeFormat('ro', { numeric: 'auto' }).format(-1, 'day'), new Intl.RelativeTimeFormat('ro').format(25, 'days'), new Intl.PluralRules('ro').select(20));
            console.log(['țap', 'zid', 'tare', 'șase', 'sare', 'ăla', 'azi', 'Ana'].sort(new Intl.Collator('ro').compare).join(), 'a10'.localeCompare('a9', 'ro', { numeric: true }));
            console.log(new Intl.ListFormat('ro').format(['unu', 'doi', 'trei']), [...new Intl.Segmenter().segment('e\\u0301👨‍👩‍👧a')].length);
            // (A plain space before PM, as in the other browsers.)
            console.log(new Intl.DurationFormat('ro', { style: 'long' }).format({ hours: 1, minutes: 30 }), new Intl.DurationFormat('ro', { style: 'digital' }).format({ hours: 1, minutes: 5, seconds: 9 }), new Intl.DateTimeFormat('ro', { ...z, day: 'numeric', month: 'long', year: 'numeric' }).formatRange(d, +d + 2 * 864e5));
            console.log(new Intl.NumberFormat('ro', { style: 'unit', unit: 'kilometer-per-hour', unitDisplay: 'long' }).format(25), new Intl.DisplayNames('ro', { type: 'region' }).of('TR'), new Intl.NumberFormat('de', { style: 'currency', currency: 'EUR' }).format(1234.5));
            try { new Intl.NumberFormat('ro', { style: 'currency' }) } catch (e) { console.log(e.name) } try { Intl.getCanonicalLocales('x_y') } catch (e) { console.log(e.name) }</script>",
        );
        assert_eq!(
            lines(&mut p),
            [
                "1.234.567,891 12,6\u{a0}% 1.01", "1.999,50\u{a0}RON -$1,999.50", "1.2M 7,00", "05.12.2026, 21:07:09", "sâmbătă, 5 decembrie 2026", "Dec 5, 2026, 9:07 PM", "5 decembrie 5",
                "ieri peste 25 de zile other", "Ana,azi,ăla,sare,șase,tare,țap,zid 1", "unu, doi și trei 3",
                "1 oră și 30 de minute 1:05:09 5–7 decembrie 2026", "25 de kilometri pe oră Turcia 1.234,50\u{a0}€", "TypeError", "RangeError"
            ]
        );
    });
}

#[test]
fn style_sheets_and_images() {
    run(|| {
        let mut p = open(
            "<style id=s>a { color: red; margin: 0 } @media print { b { color: blue } }</style><img id=i src=/x.png><script>
            const t = s.sheet; console.log(t.cssRules.length, t.cssRules[0].cssText, t.cssRules[1].cssRules[0].selectorText, document.styleSheets[0] === t);
            t.insertRule('p > q { top: 1px }', 1); t.cssRules[0].style.color = 'green'; t.deleteRule(2); console.log([...t.cssRules].map((r) => r.cssText).join(' '));
            for (const r of ['x {', '[ { }', '']) try { t.insertRule(r); console.log('mers', r) } catch (e) { console.log(e.name) }
            const c = new CSSStyleSheet(); c.replaceSync('i { left: 2px }'); document.adoptedStyleSheets = [c]; console.log(document.adoptedStyleSheets.length);
            i.onload = () => console.log('load', i.naturalWidth, i.complete); console.log(i.complete); i.decode().then(() => console.log('decode'))</script>",
        );
        let n = by_id(&p, "i");
        p.resource_loaded(n, true, 10.0, 20.0);
        assert_eq!(
            lines(&mut p),
            ["2 a { color: red; margin: 0px; } b true", "a { color: green; margin: 0px; } p > q { top: 1px; }", "mers x {", "SyntaxError", "SyntaxError", "1", "false", "load 10 true", "decode"]
        );
    });
}

/// What scripts write in a style is taken apart and put together again; what is wrong is refused.
#[test]
fn declarations() {
    run(|| {
        let mut p = open(
            "<div id=d></div><style id=s>@import url('a.css') layer(x) screen; @keyframes k { from { top: 0 } to { top: 1px } } @media SCREEN and (min-width:10px) { a{color:#F00} }</style><script>
            const s = d.style; s.margin = '1px 2px'; s.marginLeft = '3px'; console.log(s.cssText, s.marginTop, s.margin);
            s.cssText = 'border: 1px solid red; color: green!; width: 10'; console.log(s.cssText, s.borderLeftColor, s.length); s.color = 'nu'; console.log(s.color === '');
            s.cssText = 'border: 1px solid var(--c); border-top: 0'; console.log(s.cssText, s.borderLeftWidth === '');
            s.cssText = ''; s.background = 'url(a.png) no-repeat 50% / cover, red'; s.font = 'italic bold 12px/1.5 Arial, sans-serif'; console.log(s.backgroundSize, s.fontFamily, s.lineHeight, s.font);
            s.cssText = ''; s.webkitTransform = 'rotate(1deg)'; s.setProperty('width', '5px', 'important'); s.width = 'x'; console.log(d.getAttribute('style'));
            console.log(CSS.supports('display', 'grid'), CSS.supports('display', 'cub'), CSS.supports('(width: 1px) and (not (color: 5))'), 'marginTop' in s, 'cub' in s);
            const [i, k, m] = s_.cssRules; console.log(i.href, i.layerName, i.media.mediaText, k[1].keyText, m.cssText)</script>".replace("s_.", "document.getElementById('s').sheet.").as_str(),
        );
        assert_eq!(
            lines(&mut p),
            [
                "margin: 1px 2px 1px 3px; 1px 1px 2px 1px 3px", "border: 1px solid red; red 17", "true", "border: 1px solid var(--c); border-top: 0px; true",
                "cover, auto Arial, sans-serif 1.5 italic bold 12px / 1.5 Arial, sans-serif", "transform: rotate(1deg); width: 5px !important;", "true false true true false",
                "a.css x screen 100% @media screen and (min-width: 10px) {\n  a { color: rgb(255, 0, 0); }\n}"
            ]
        );
    });
}

/// Streams of bytes that write straight into the memory of the reader, and a stream that goes through a message.
#[test]
fn streams() {
    run(|| {
        let mut p = open(
            "<script>(async () => {
            const r = new ReadableStream({ type: 'bytes', pull(c) { const q = c.byobRequest; q.view[0] = 7; q.respond(1); } }).getReader({ mode: 'byob' });
            const a = await r.read(new Uint8Array(4)); console.log(a.done, a.value.length, a.value[0], a.value.buffer.byteLength);
            const t = new TransformStream({ transform(x, c) { c.enqueue(x * 2); } }), w = t.writable.getWriter(); w.write(1); w.write(2); w.close();
            let sum = 0; for await (const x of structuredClone(t.readable, { transfer: [t.readable] })) sum += x; console.log(sum);
            const z = new Response(new Blob(['ana are mere '.repeat(50)]).stream().pipeThrough(new CompressionStream('brotli'))), b = await z.bytes();
            console.log(b.length < 60, (await new Response(new Blob([b]).stream().pipeThrough(new DecompressionStream('brotli'))).text()).length);
            })().catch((e) => console.log(e.message));</script>",
        );
        assert_eq!(lines(&mut p), ["false 1 7 4", "6", "true 650"]);
    });
}

#[test]
fn xpath() {
    run(|| {
        let mut p = open(
            "<ul id=u><li class=a>1<li>2<li class=a>3</ul><p>x <b>y</b></p><script>
            const s = (e) => document.evaluate(e, document, null, 2).stringValue, n = (e) => document.evaluate(e, document, null, 1).numberValue;
            console.log(n('count(//li)'), n('sum(//li[@class=\"a\"])'), n('2 * 3 - 8 div 2 mod 3'), s('//li[last()]'), s('//li[2]/following-sibling::*'), s('normalize-space(//p)'));
            console.log(s('substring(\"12345\", 2, 3)'), s('translate(\"bar\",\"abc\",\"AB\")'), s('string(//LI[position()=1]/@class)'), document.evaluate('//li | //b', document, null, 7).snapshotLength);
            console.log(document.evaluate('boolean(//i) or not(//q)', document, null, 0).booleanValue, document.evaluate('ancestor::*[@id]', document.querySelector('li'), null, 9).singleNodeValue.id);
            for (const e of ['//li[', 'x:y', 'foo()']) try { document.evaluate(e, document) } catch (x) { console.log(x.name) }</script>",
        );
        assert_eq!(lines(&mut p), ["3 4 5 3 3 x y", "234 BAr a 4", "true u", "SyntaxError", "NamespaceError", "SyntaxError"]);
    });
}

#[test]
fn web_socket() {
    run(|| {
        let mut p = open(
            "<script>const w = new WebSocket('/viu', ['a']); w.binaryType = 'arraybuffer'; try { w.send('x') } catch (e) { console.log(e.name) }
            w.onopen = () => { console.log('open', w.protocol, w.url); w.send('salut'); w.send(new Uint8Array([65])) };
            w.onmessage = (e) => { console.log(typeof e.data === 'string' ? e.data : new Uint8Array(e.data)[0], e.origin); if (e.data === 'gata') w.close(1000, 'pa') };
            w.onclose = (e) => console.log('close', e.code, e.wasClean, w.readyState)</script>",
        );
        let id = p.page().world.sockets[0].0;
        p.socket(id, SocketEvent::Open("a".into()));
        p.socket(id, SocketEvent::Bytes(vec![7]));
        p.socket(id, SocketEvent::Text("gata".into()));
        p.socket(id, SocketEvent::Text("prea tarziu".into()));
        p.socket(id, SocketEvent::Close { code: 1000, reason: "pa".into(), clean: true });
        assert_eq!(lines(&mut p), ["InvalidStateError", "open a wss://exemplu.ro/viu", "7 wss://exemplu.ro", "gata wss://exemplu.ro", "close 1000 true 3"]);
        let asked: Vec<&str> = p.page().world.sockets.iter().map(|x| x.1.as_str()).collect();
        assert_eq!(asked, ["open wss://exemplu.ro/viu a", "text salut", "bytes A", "close 1000 pa"]);
    });
}

#[test]
fn streams_and_transferred_buffers() {
    let mut p = open("<script>(async () => {\
        const up = new TransformStream({ transform(c, k) { k.enqueue(c.toUpperCase()) } });\
        const src = new ReadableStream({ start(c) { for (const t of ['un', ' doi', ' ț']) c.enqueue(t); c.close() } });\
        let out = ''; for await (const t of src.pipeThrough(up).pipeThrough(new TextEncoderStream()).pipeThrough(new TextDecoderStream())) out += t; console.log(out);\
        const seen = []; await new Response('abcdef').body.pipeTo(new WritableStream({ write(c) { seen.push(c.length) }, close() { seen.push('gata') } })); console.log(seen.join());\
        const r = new Blob(['abcdef']).stream().getReader({ mode: 'byob' }); const a = await r.read(new Uint8Array(4)), b = await r.read(new Uint8Array(4)), c = await r.read(new Uint8Array(4)); console.log(a.value.length, b.value.length, c.done);\
        const [x, y] = new Response('tee').body.tee(); console.log(await new Response(x).text(), await new Response(y).text());\
        const buf = new ArrayBuffer(8), copy = structuredClone({ v: new Uint8Array(buf) }, { transfer: [buf] }); console.log(buf.byteLength, copy.v.length);\
        await new ReadableStream({ pull(c) { c.enqueue(1) } }).pipeTo(new WritableStream({ write() { throw new RangeError('plin') } })).catch(e => console.log(e.message));\
        })()</script>");
    assert_eq!(lines(&mut p), ["UN DOI Ț", "6,gata", "4 2 true", "tee tee", "0 8", "plin"]);
}

#[test]
fn scrolling_resizing_and_media_queries() {
    let mut p = open("<div id=d></div><script>\
        const m = matchMedia('(max-width: 600px)'); m.addEventListener('change', e => console.log('media', e.matches, m.matches));\
        onresize = () => console.log('resize', innerWidth); addEventListener('scroll', () => console.log('scroll', scrollY)); document.addEventListener('scrollend', () => console.log('end'));\
        d.addEventListener('scroll', () => console.log('box', d.scrollTop));\
        const q = t => matchMedia(t).matches;\
        console.log(q('screen and (min-width: 1000px)'), q('print'), q('not print'), q('(400px <= width <= 2000px)'), q('(width < 10em)'), q('(min-width: 5px) and (orientation: portrait)'), q('(min-width: 9999px), (hover)'), q('not (hover)'), q('(nimic)'), q('((min-width: 1px) or (grid)) and (color)'));\
        performance.mark('a'); performance.measure('b', 'a'); console.log(performance.getEntriesByType('measure')[0].name, performance.getEntries().map(e => e.entryType).length);\
        d.ariaLabel = 'x'; d.role = null; console.log(d.outerHTML)</script>");
    assert_eq!(lines(&mut p), ["true false true true false false true false false true", "b 4", "<div id=\"d\" aria-label=\"x\"></div>"]);
    p.page_mut().world.window = Some((500.0, 400.0));
    p.resized();
    p.page_mut().set_scroll(None, 0.0, 50.0);
    p.scrolled(None);
    assert_eq!(lines(&mut p), ["resize 500", "media true true", "scroll 50", "end"]);
    p.run_script("d.scrollTo({ top: 30 }); scrollBy(0, 10); scrollTo(0, 60)", "t").unwrap();
    assert_eq!(lines(&mut p), ["box 30", "scroll 60", "end"]);
}

/// `indexedDB`: what a transaction commits is there in the next visit, with the types of the values; an aborted one leaves nothing.
#[test]
fn databases_last_between_visits() {
    let mut p = open("<script>const r = indexedDB.open('magazin', 3);\
        r.onupgradeneeded = e => { const s = r.result.createObjectStore('produse', {keyPath: 'id', autoIncrement: true}); s.createIndex('pret', 'pret'); console.log('de la', e.oldVersion); };\
        r.onsuccess = () => { const t = r.result.transaction('produse', 'readwrite'), s = t.objectStore('produse');\
          s.add({nume: 'măr', pret: 5, zi: new Date(7), m: new Map([[1, {a: undefined}]]), b: new Uint8Array([1, 2])}); s.add({nume: 'pară', pret: 3});\
          t.oncomplete = () => { const u = r.result.transaction('produse', 'readwrite'); u.objectStore('produse').delete(2).onsuccess = () => u.abort(); u.onabort = () => console.log('gata'); }; };</script>");
    assert_eq!(lines(&mut p), ["de la 0", "gata"]);
    let kept = std::mem::take(&mut p.page_mut().world.databases);
    assert_eq!(kept.len(), 3);
    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/alta.html".into();
    tree.world.now_ms = Some(now);
    tree.world.databases = kept;
    tree.open("<script>const r = indexedDB.open('magazin'); r.onsuccess = () => { const s = r.result.transaction('produse').objectStore('produse');\
        s.index('pret').getAll().onsuccess = e => { const [x, y] = e.target.result; console.log(r.result.version, x.nume, y.nume, y.zi.getTime(), y.m.get(1).hasOwnProperty('a'), y.b.length); }; }</script>");
    let mut q = Page::new(tree, Limits::default()).expect("the prelude runs");
    q.load();
    assert_eq!(lines(&mut q), ["3 pară măr 7 true 2"]);
}

/// Workers: a small world of their own, messages both ways, errors that reach the page, `importScripts`, the end.
#[test]
fn workers() {
    let mut p = open("<script>const make = (t, o) => new Worker(URL.createObjectURL(new Blob([t])), o);\
        const lib = URL.createObjectURL(new Blob(['const twice = x => 2 * x'], {type: 'text/javascript'}));\
        const a = make(`importScripts('${lib}'); onmessage = e => { const [n, port] = e.data; port.postMessage([twice(n), typeof window, typeof document, self instanceof DedicatedWorkerGlobalScope]); }`);\
        const c = new MessageChannel(); c.port1.onmessage = e => { console.log(e.data.join(), e.data instanceof Array); a.terminate(); };\
        a.postMessage([21, c.port2], [c.port2]);\
        const b = make('throw new Error(\"rău\")'); b.onerror = e => { console.log('eroare', e.message); e.preventDefault(); };\
        const d = make('not a script ('); d.onerror = e => console.log('stricat', e.constructor.name);\
        const m = make('postMessage(typeof import.meta.url); close()', {type: 'module'}); m.onmessage = e => console.log('modul', e.data);</script>");
    let mut l = lines(&mut p);
    l.sort();
    assert_eq!(l, ["42,undefined,undefined,true true", "eroare Uncaught Error: rău", "modul string", "stricat Event"]);
}

/// Answers that come piece by piece: `fetch` with a reader, `XMLHttpRequest`, `EventSource` and its return after a break.
#[test]
fn answers_in_pieces() {
    let mut p = open("<script>fetch('/a').then(async r => { const t = []; for await (const b of r.body.pipeThrough(new TextDecoderStream())) t.push(b); console.log(r.status, t.join('|')); });\
        const x = new XMLHttpRequest(); x.open('GET', '/b'); x.onprogress = () => console.log('xhr', x.readyState, x.responseText); x.onload = () => console.log('gata', x.response); x.send();\
        const s = new EventSource('/c'); s.onmessage = e => console.log('știre', e.data, e.lastEventId); s.addEventListener('alt', e => console.log('alt', e.data)); s.onerror = () => console.log('pauză', s.readyState);</script>");
    let r: Vec<Request> = p.page_mut().world.requests.drain(..).collect();
    let header = |v: &str| [("Content-Type".to_string(), v.to_string())];
    p.response_start(r[0].id, 200, "OK", &header("text/plain"));
    p.response_data(r[0].id, "a\u{103}".as_bytes()[..2].to_vec());
    p.response_data(r[0].id, "a\u{103}b".as_bytes()[2..].to_vec());
    p.response_end(r[0].id, Ok(()));
    p.response_start(r[1].id, 200, "OK", &header("text/plain"));
    p.response_data(r[1].id, b"unu".to_vec());
    p.response_data(r[1].id, b" doi".to_vec());
    p.response_end(r[1].id, Ok(()));
    p.response_start(r[2].id, 200, "OK", &header("text/event-stream"));
    for part in ["id: 7\nda", "ta: x\r", "\ndata: y\n\n:nimic\nretry: 50\nevent: alt\ndata\ndata:z\n\n"] {
        p.response_data(r[2].id, part.as_bytes().to_vec());
    }
    p.response_end(r[2].id, Err("întrerupt".into()));
    let l = lines(&mut p);
    assert_eq!(l, ["200 a|ăb", "xhr 3 unu", "xhr 3 unu doi", "gata unu doi", "știre x\ny 7", "alt \nz", "pauză 0"]);
    let again: Vec<Request> = p.page_mut().world.requests.drain(..).collect();
    assert_eq!(again.len(), 1);
    assert!(again[0].headers.contains(&("Last-Event-ID".to_string(), "7".to_string())));
}

/// Custom elements: callbacks run when the operation that caused them ends; ElementInternals puts the element in its form.
#[test]
fn custom_elements_and_forms() {
    let mut p = open("<form id=f><fieldset id=s><x-camp name=oras></x-camp></fieldset><input type=checkbox id=b></form><script>const l = [];\
        customElements.define('x-camp', class extends HTMLElement { static formAssociated = true; static observedAttributes = ['a'];\
          constructor() { super(); this.i = this.attachInternals(); this.i.setFormValue('Iași'); this.i.states.add('nou'); }\
          connectedCallback() { l.push('c' + this.childNodes.length); } attributeChangedCallback(n, o, v) { l.push(n + o + v); }\
          formAssociatedCallback(f) { l.push(f ? f.id : '-'); } formDisabledCallback(d) { l.push(d); } });\
        const x = document.querySelector('x-camp'); l.push(new FormData(f).get('oras'), x.matches(':state(nou):defined:enabled')); s.disabled = true; l.push([...new FormData(f)].length, x.matches(':disabled'));\
        x.setAttribute('a', 1); const d = document.createElement('div'); d.innerHTML = '<x-camp a=2><b></b></x-camp>'; l.push('gata'); document.body.append(d); d.remove();\
        b.click(); l.push(document.querySelector('input:checked') === b); b.focus(); l.push(b.matches(':focus'), f.matches(':focus-within')); console.log(l.join());</script>");
    assert_eq!(lines(&mut p), ["c0,f,Iași,true,true,0,true,anull1,anull2,gata,c1,true,true,true"]);
}

/// Nodes and frames that nobody needs go away; those that a script still holds stay whole.
#[test]
fn memory_of_unused_nodes_and_frames() {
    let mut p = open("<body><div id=d></div><script>const keep = document.createElement('p'); keep.innerHTML = '<b><i>x</i></b>'; keep.firstChild.firstChild.mine = 7; const deep = keep.querySelector('i');\
        const r = document.createRange(); { const t = document.createElement('u'); t.innerHTML = 'abc'; r.selectNodeContents(t); }\
        const tpl = document.createElement('template'); tpl.innerHTML = '<a>1</a>'; const im = tpl.content.firstChild;\
        let n = 0; function make() { for (let i = 0; i < 500; i++) { d.innerHTML = '<span><em>a</em></span>'; const e = d.firstChild; e.onclick = () => e; } if (++n < 40) setTimeout(make); } make();\
        let k = 0; function frames() { const f = document.createElement('iframe'); document.body.append(f); f.contentWindow.x = f.contentDocument.createElement('p'); f.remove(); if (++k < 300) setTimeout(frames); else console.log('cadre', k); } frames();\
        setTimeout(() => { const i = document.createElement('iframe'); document.body.append(i); console.log(typeof i.contentWindow, deep.mine, deep.parentNode.parentNode === keep, r.toString(), im.parentNode === tpl.content, tpl.innerHTML); }, 5000);</script>");
    assert_eq!(lines(&mut p), ["cadre 300", "object 7 true abc true <a>1</a>"]);
    p.free_unused();
    assert!(p.page().count() < 200, "{} nodes are still here", p.page().count());
}

/// The realms of frames taken out in one script go while it runs (part 373); a closed document that a script still holds,
/// or only a node of it, stays the same object, with what was put on it.
#[test]
fn closed_frames_go_at_once_unless_held() {
    let mut p = open("<body><script>let doc3, p5, b7, late, d9;\
        for (let i = 0; i < 60; i++) { const f = document.createElement('iframe'); document.body.append(f); const d = f.contentDocument; d.mark = i;\
          if (i === 3) doc3 = d; if (i === 5) p5 = d.createElement('p'); if (i === 7) { b7 = d.body.appendChild(d.createElement('b')); b7.tag = 7; } if (i === 9) d9 = d;\
          f.remove(); if (i === 9) { late = d9.createElement('i'); d9 = null; } }\
        console.log(doc3.mark, doc3 === doc3.body.ownerDocument, p5.ownerDocument.mark, b7.ownerDocument.mark, b7.tag, b7.parentNode === b7.ownerDocument.body, late.ownerDocument.mark, doc3.defaultView);</script>");
    assert_eq!(lines(&mut p), ["3 true 5 7 7 true 9 null"]);
    let n = p.engine().realms_in_use();
    assert!(n < 24, "{n} realms are still in use");
}

/// Import maps: bare names, whole folders, other rules for some modules; a blocked name.
#[test]
fn import_maps() {
    let mut p = open("<script type=importmap>{\"imports\": {\"vue\": \"data:text/javascript,export default 'vue'\", \"lib/\": \"/l/\", \"rău\": \"fără adresă\"}, \"scopes\": {\"/l/\": {\"vue\": \"data:text/javascript,export default 'alt vue'\"}}}</script>\
        <script type=module>import v from 'vue'; console.log(v, import.meta.resolve('lib/x.js'), import.meta.url); try { import.meta.resolve('rău') } catch (e) { console.log(e.name) } try { await import('necunoscut') } catch (e) { console.log(e.name) }</script>");
    let l = lines(&mut p);
    assert_eq!(l[1..], ["vue https://exemplu.ro/l/x.js https://exemplu.ro/pagina.html", "TypeError", "TypeError"]);
}

/// The quick ways of the usual changes say the same as the long ones (which run when something watches the page).
#[test]
fn quick_ways_agree_with_the_long_ones() {
    run(|| {
        let script = "function play() { const out = [], d = document.createElement('div'), say = () => out.push(d.innerHTML);\
            d.append('a', document.createElement('i'), 'b'); say(); d.insertBefore(d.lastChild, d.firstChild); say(); d.firstChild.remove(); say();\
            d.innerHTML = '<p onclick=\"this.k = 1\">x<input value=v><template><u>t</u></template></p><s></s>'; const p = d.firstChild; p.querySelector('input').value = 'w'; p.className = 'c d'; p.classList.toggle('c'); p.classList.add('e'); p.dataset.oneTwo = 3; p.style.marginTop = '2px'; p.style.color = 'red'; say();\
            const c = p.cloneNode(true); c.click(); out.push(c.k, c.querySelector('input').value, c.querySelector('template').content.firstChild.textContent, c.outerHTML === p.outerHTML);\
            d.replaceChildren(c, 'z'); say(); c.textContent = 'q'; say(); d.textContent = ''; say();\
            try { p.appendChild(p); } catch (e) { out.push(e.name); } try { p.insertBefore(d, c); } catch (e) { out.push(e.name); }\
            const box = document.createElement('section'), b = box.appendChild(document.createElement('b')); document.body.append(box);\
            for (const [x, f] of [[document, 0], [box, true], [box, false], [b, false]]) x.addEventListener('go', (e) => out.push([e.eventPhase, e.currentTarget.nodeName, e.target.nodeName, e.composedPath().length].join()), !!f);\
            b.addEventListener('go', () => b.addEventListener('go', () => out.push('late')), true); b.dispatchEvent(new Event('go', { bubbles: true })); box.remove(); document.removeEventListener; return out.join('|'); }\
            const one = play(); new MutationObserver(() => {}).observe(document, { childList: true, subtree: true, attributes: true }); document.createRange(); const two = play();\
            customElements.define('x-y', class extends HTMLElement {}); const three = play(); document.body.attachShadow({ mode: 'open' }); const four = play();\
            const cut = (t) => t.split('|').filter((x) => !x.startsWith('3,#document')).join('|'); console.log(cut(one) === cut(two), cut(two) === cut(three), cut(three) === cut(four)); console.log(one);";
        let mut p = open(&format!("<body><script>{script}</script>"));
        let l = lines(&mut p);
        assert_eq!(l[0], "true true true", "{l:#?}");
        assert!(l[1].contains("|1|w|t|true|") && l[1].ends_with("|1,SECTION,B,6|2,B,B,6|late|3,SECTION,B,6|3,#document,B,6") && l[1].contains("HierarchyRequestError"), "{}", l[1]);
    });
}

/// A tree that a script doubles again and again meets the step budget, like any endless work.
#[test]
fn copies_have_a_price() {
    run(|| {
        let mut p = open("<body><script>const d = document.createElement('div'); d.append('x'); for (;;) d.append(d.cloneNode(true));</script><script>console.log('mai departe')</script>");
        assert!(lines(&mut p).iter().any(|l| l == "mai departe"));
    });
}

/// `document.write`: pieces of tags, scripts inside, frames, and scripts that come too late to write.
#[test]
fn document_write_goes_into_the_parser() {
    run(|| {
        let mut p = open("<body><script>document.write('<p id=a>unu <b'); document.write('>doi</b></p><script>document.write(\"<i>trei</i>\"); window.n = document.body.lastChild.localName<\\/script><u>patru</u><sp')</script>an>cinci</span>\
            <script>console.log(n, [...document.body.children].filter((e) => e.localName !== 'script').map((e) => e.outerHTML).join(''));\
            const f = document.body.appendChild(document.createElement('iframe')), d = f.contentDocument; d.open(); d.write('<title>T</title><p>x<script>parent.console.log(\"in cadru\", document.title)<\\/script>'); d.write('y'); d.close(); console.log(d.body.textContent.includes('y'), d.readyState);\
            document.querySelector('span').remove(); addEventListener('load', () => setTimeout(() => console.log(d.readyState, document.querySelector('q') !== null)));</script>\
            <script type=module>document.write('<q>tarziu</q>')</script>");
        let l = lines(&mut p);
        assert_eq!(l, ["i <p id=\"a\">unu <b>doi</b></p><i>trei</i><u>patru</u><span>cinci</span>", "in cadru T", "true interactive", "complete false"], "{l:#?}");
    });
}

/// Shadow roots written in the page, also around a script that runs inside one.
#[test]
fn shadow_roots_written_in_html() {
    run(|| {
        let mut p = open("<body><div id=h><template shadowrootmode=open shadowrootserializable><slot></slot><button>b</button><script>console.log(document.getElementById('h').shadowRoot.querySelector('button').textContent)</script><em>e</em></template>lumina</div>\
            <script>const h = document.getElementById('h'), r = h.shadowRoot; console.log(h.innerHTML, r.querySelector('em') !== null, r.querySelector('slot').assignedNodes().length);\
            r.querySelector('button').focus(); console.log(document.activeElement.id, r.activeElement.localName); const c = document.createElement('div'); c.setHTMLUnsafe('<p><template shadowrootmode=closed>z</template></p>'); console.log(c.innerHTML, 'shadowRootMode' in HTMLTemplateElement.prototype, h.getHTML({ serializableShadowRoots: true }).length > 60)</script>");
        let l = lines(&mut p);
        assert_eq!(l, ["b", "lumina true 1", "h button", "<p></p> true true"], "{l:#?}");
    });
}

/// A page over a network: `answer` gives the order in which what was asked arrives.
fn open_slow(html: &str, files: &[(&str, &str)], order: impl Fn(&[String]) -> usize) -> Vec<String> {
    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/pagina.html".into();
    tree.world.now_ms = Some(now);
    tree.world.loads = Some(Vec::new());
    tree.open(html);
    let mut p = Page::new(tree, Limits { max_steps: 20_000_000, ..Limits::default() }).expect("the prelude runs");
    p.load();
    let mut waiting: Vec<(u32, String)> = Vec::new();
    loop {
        waiting.extend(p.page_mut().world.loads.as_mut().expect("slow").drain(..));
        if waiting.is_empty() {
            break;
        }
        let names: Vec<String> = waiting.iter().map(|w| w.1.trim_start_matches("https://exemplu.ro/").to_string()).collect();
        let (id, _) = waiting.remove(order(&names));
        let name = &names[order(&names)];
        let kind = if name.ends_with(".css") { "text/css" } else if name.ends_with(".html") { "text/html" } else { "text/javascript" };
        p.loaded(id, files.iter().find(|f| f.0 == name).map(|f| Resource { url: String::new(), content_type: kind.into(), body: f.1.into() }));
    }
    lines(&mut p)
}

/// The parser waits only for the scripts it has to; `async` ones run when they arrive, `defer` ones in order, `load` last.
#[test]
fn scripts_arrive_in_their_own_time() {
    let html = "<script>addEventListener('load', () => console.log('load')); document.addEventListener('DOMContentLoaded', () => console.log('gata'));</script>\
        <script src=d1.js defer></script><script src=a.js async></script><script src=d2.js defer></script><script src=lipsa.js async onerror=\"console.log('lipsa')\"></script>\
        <script>for (const n of ['o1.js', 'o2.js']) { const s = document.createElement('script'); s.async = false; s.src = n; document.head.append(s); }</script>\
        <script src=b.js></script><p id=p>text</p><script>console.log('final')</script>";
    let files = [("d1.js", "console.log('d1', !!document.getElementById('p'))"), ("d2.js", "console.log('d2')"), ("a.js", "document.write('nu'); console.log('a', !!document.getElementById('p'), document.currentScript.async)"), ("b.js", "console.log('b', !!document.getElementById('p'))"), ("o1.js", "console.log('o1')"), ("o2.js", "console.log('o2')")];
    // The last one asked arrives first.
    assert_eq!(open_slow(html, &files, |w| w.len() - 1), ["b false", "final", "o1", "o2", "script not found: https://exemplu.ro/lipsa.js", "lipsa", "a true true", "d1 true", "d2", "gata", "load"]);
    // In the order they were asked.
    assert_eq!(open_slow(html, &files, |_| 0), ["a false true", "script not found: https://exemplu.ro/lipsa.js", "lipsa", "o1", "o2", "b false", "final", "d1 true", "d2", "gata", "load"]);
}

/// Modules come with everything they import, each file once; `import()` does not hold the page.
#[test]
fn modules_arrive_together() {
    let html = "<script type=module src=m1.js></script><script type=module src=m2.js onerror=\"console.log('m2 lipsa')\"></script>\
        <script>addEventListener('load', () => console.log('load')); import('./tarziu.js').then(m => console.log(m.default), e => console.log(e.name)); import('./nu.js').catch(e => console.log('nu', e.name));</script>\
        <script type=module>import s from './stil.css' with { type: 'css' }; console.log(s instanceof CSSStyleSheet, s.cssRules[0].cssText)</script><iframe src=cadru.html onload=\"console.log('cadru')\"></iframe>";
    let files = [("m1.js", "import {c} from './c.js'; import './c.js'; console.log('m1', c)"), ("c.js", "console.log('c'); export const c = 5;"), ("m2.js", "import './nu-exista.js'; console.log('nu')"), ("tarziu.js", "import {c} from './c.js'; export default 'tarziu ' + c;"), ("stil.css", "p { background: url(a.png) }"), ("cadru.html", "<p>x")];
    let mut l = open_slow(html, &files, |w| w.len() - 1);
    assert!(l.iter().position(|x| x == "load") > l.iter().position(|x| x == "m1 5") && l.iter().position(|x| x == "load") > l.iter().position(|x| x == "cadru"));
    l.sort();
    assert_eq!(l, ["c", "cadru", "load", "m1 5", "m2 lipsa", "module not found: https://exemplu.ro/nu-exista.js", "module not found: https://exemplu.ro/nu.js", "nu TypeError", "tarziu 5", "true p { background: url(\"https://exemplu.ro/a.png\"); }"]);
}

/// Scripts that keep adding scripts do not hold the browser: the work goes on in later tasks.
#[test]
fn endless_scripts_give_way() {
    let mut p = open("<script>window.n = 0; window.f = () => { n++; const s = document.createElement('script'); s.src = 'data:text/javascript,f()'; document.head.append(s); s.remove(); }; f();</script>");
    for _ in 0..3 {
        assert_eq!(p.next_timer(), Some(0.0));
        p.run_timer();
    }
    p.run_script("console.log(n > 100)", "x").unwrap();
    assert_eq!(p.page_mut().world.lines.last().map(String::as_str), Some("true"));
}

/// Subresource Integrity: a file with another content does not run.
#[test]
fn integrity_is_checked() {
    let l = open_slow("<script src=x.js integrity='sha256-T8sLfJVBd8VRMpCGxaVDnyHoDPKOTlQlpjMVcwCMe3I= sha384-nimic' onerror=\"console.log('oprit')\"></script>", &[("x.js", "console.log('x')")], |_| 0);
    assert_eq!(l, ["script not found: https://exemplu.ro/x.js", "oprit"]);
    let hash = "<script>crypto.subtle.digest('SHA-256', new TextEncoder().encode(\"console.log('x')\")).then(b => { const s = document.createElement('script'); s.integrity = 'sha256-' + btoa(String.fromCharCode(...new Uint8Array(b))); s.src = 'x.js'; document.head.append(s); })</script>";
    assert_eq!(open_slow(hash, &[("x.js", "console.log('x')")], |_| 0), ["x"]);
}

/// Uncaught errors say the file and the line, also for scripts inside the page and for code made from text.
#[test]
fn errors_know_their_place() {
    let html = "<!doctype html>\n<script>onerror = (m, f, l, c, e) => { console.log(m, f.split('/').pop(), l, c); return true; }</script>\n<script>\nfunction a() {\n  return nimic;\n}\nsetTimeout(() => a(), 1);\nsetTimeout(() => { throw 5 }, 2);\n</script>\n<script>\n let x = ;</script><script src=e.js></script>\n<script>try { null.q } catch (e) { console.log(e.stack.split('/').pop()) }</script>";
    let l = open_slow(html, &[("e.js", "\n\nconst o = {};\no.f();")], |_| 0);
    assert_eq!(l, ["Uncaught SyntaxError: Unexpected token ';' pagina.html 11 10", "Uncaught TypeError: o.f is not a function e.js 4 3", "pagina.html:12:12", "Uncaught ReferenceError: nimic is not defined pagina.html 5 3", "Uncaught 5 pagina.html 8 20"]);
}

/// `unhandledrejection` and `rejectionhandled`; a page that stops the first one keeps the log clean.
#[test]
fn rejected_promises_are_told() {
    let mut p = open("<script>onunhandledrejection = e => { console.log(e.type, e.reason, e.promise === window.p); if (e.reason === 1) e.preventDefault(); };\
        onrejectionhandled = e => console.log(e.type, e.promise === p); addEventListener('load', () => console.log('load'));\
        window.p = Promise.reject(1); Promise.reject(2); Promise.reject(3).catch(() => {}); (async () => { throw new Error('a') })(); setTimeout(() => p.catch(() => {}), 50);</script>");
    assert_eq!(lines(&mut p), ["unhandledrejection 1 true", "unhandledrejection 2 false", "Uncaught (in promise) 2", "unhandledrejection Error: a false", "Uncaught (in promise) Error: a", "load", "rejectionhandled true"]);
}

/// A script put into the page by another one shares its `let` and `class` with the rest; `<details>` tells when it opens.
#[test]
fn inserted_scripts_and_details() {
    let mut p = open("<details id=a name=g open ontoggle=\"console.log('a', event.oldState, event.newState)\"><summary>x</summary>y</details><details id=b name=g ontoggle=\"console.log('b', event.newState)\"></details>\
        <script>const s = document.createElement('script'); s.textContent = 'let dinamic = 7; class Nou {}'; document.head.append(s);</script>\
        <script>console.log(dinamic, typeof Nou); b.open = true; console.log(a.open);</script>");
    assert_eq!(lines(&mut p), ["7 function", "false", "b open", "a closed closed"]);
}

/// A shadow tree with a registry of its own: the same name is another element there.
#[test]
fn registries_of_shadow_trees() {
    let mut p = open("<x-a></x-a><div id=h></div><div id=g><template shadowrootmode=open shadowrootcustomelementregistry><x-a></x-a></template></div><script>\
        const C = (n) => class extends HTMLElement { connectedCallback() { console.log(n); } }; customElements.define('x-a', C('pagina'));\
        const r = new CustomElementRegistry(); r.define('x-a', C('umbra'));\
        const s = h.attachShadow({ mode: 'open', customElementRegistry: r }); s.innerHTML = '<x-a></x-a>';\
        console.log(s.customElementRegistry === r, s.firstChild.customElementRegistry === r, document.customElementRegistry === customElements, g.shadowRoot.customElementRegistry);\
        r.initialize(g.shadowRoot); document.body.append(document.createElement('x-a', { customElementRegistry: r }));\
        console.log(h.getHTML({ shadowRoots: [s] }));</script>");
    assert_eq!(lines(&mut p), ["pagina", "umbra", "true true true null", "umbra", "umbra", "<template shadowrootmode=\"open\" shadowrootcustomelementregistry=\"\"><x-a></x-a></template>"]);
}

/// Popovers and dialogs: buttons open them without a script, a click outside and Esc close them, the focus goes in and comes back.
#[test]
fn popovers_and_dialogs() {
    run(|| {
        let mut p = open(
            "<button id=b popovertarget=m>meniu</button><div id=m popover><button id=i autofocus>unu</button><div id=n popover=hint>indiciu</div></div><p id=x>text</p>\
            <button id=c commandfor=d command=show-modal>cere</button><dialog id=d><button id=z commandfor=d command=close value=da>da</button></dialog><script>\
            const st = () => [m, n, d].map((e) => +e.matches(':popover-open, :modal')).join('');\
            for (const e of [m, n, d]) { e.onbeforetoggle = (v) => console.log(e.id, v.newState, v.source?.id); } d.onclose = () => console.log('close', d.returnValue, document.activeElement.id); d.oncancel = () => console.log('cancel');\
            onkeyup = () => console.log(st(), document.activeElement.id); onmouseup = () => console.log(st(), document.activeElement.id);</script>",
        );
        let click = |p: &mut Page<Arbore>, id: &str| {
            let n = Some(by_id(p, id));
            for k in ["move", "down", "up"] {
                p.mouse(k, n, 1.0, 1.0, 0);
            }
            lines(p)
        };
        let esc = |p: &mut Page<Arbore>| {
            p.key(true, "Escape", "Escape");
            p.key(false, "Escape", "Escape");
            lines(p)
        };
        assert_eq!(click(&mut p, "b"), ["000 b", "m open b"]);
        p.run_script("n.showPopover()", "proba").ok();
        assert_eq!(click(&mut p, "i"), ["n open undefined", "n closed undefined", "100 i"]);
        assert_eq!(click(&mut p, "x"), ["m closed undefined", "000 "]);
        assert_eq!(click(&mut p, "b"), ["000 b", "m open b"]);
        assert_eq!(esc(&mut p), ["m closed undefined", "000 b"]);
        assert_eq!(click(&mut p, "c"), ["000 c", "d open c"]);
        // Behind a modal dialog nothing can be pressed.
        assert!(!click(&mut p, "b").iter().any(|l| l.starts_with("m open")));
        assert_eq!(click(&mut p, "z"), ["001 z", "d closed z", "close da c"]);
        click(&mut p, "c");
        assert_eq!(esc(&mut p), ["cancel", "d closed undefined", "000 c", "close da c"]);
        // The button with the focus goes away while the dialog is open: the key still closes it.
        click(&mut p, "c");
        p.run_script("z.remove()", "proba").ok();
        assert_eq!(esc(&mut p)[..2], ["cancel", "d closed undefined"]);
    });
}

/// `location` changes by its parts and cannot be tampered with; an empty address keeps the old one; origins as objects.
#[test]
// (A fragment set by a script while the page still loads takes the place of the entry: HTML 7.2.4, "Location-object navigate".)
fn location_and_origins() {
    let mut p = open("<iframe id=f srcdoc=x></iframe><script>\
        history.pushState(1, '', '?a=1#b'); history.pushState(2, '', ''); console.log(location.href.split('/').pop(), history.state);\
        location.hash = 'b'; console.log(history.length); location.hash = 'c'; console.log(location.hash, history.length);\
        for (const x of ['1', ':', '\u{2020}x']) try { location.protocol = x; console.log('?'); } catch (e) { console.log(e.name); }\
        console.log(Reflect.setPrototypeOf(location, {}), Reflect.defineProperty(location, 'href', { value: 1 }), Object.hasOwn(document, 'location'), `${location}` === location.href);\
        const o = Origin.from('https://a.exemplu.ro/x'), q = Origin.from('https://exemplu.ro'), z = new Origin(); console.log(o.opaque, o.isSameOrigin(q), o.isSameSite(q), z.opaque, z.isSameOrigin(Origin.from(z)), Origin.from(window).isSameOrigin(q));\
        console.log(Origin.from('https://a.co.uk').isSameSite(Origin.from('https://b.co.uk')));\
        f.sandbox = 'allow-scripts'; console.log(f.getAttribute('sandbox'), f.sandbox.length, location.ancestorOrigins.length, f.contentWindow.location.ancestorOrigins[0]);</script>");
    assert_eq!(
        lines(&mut p),
        ["pagina.html?a=1#b 2", "3", "#c 3", "SyntaxError", "SyntaxError", "SyntaxError", "false false true true", "false false true true true true", "false", "allow-scripts 1 0 https://exemplu.ro"]
    );
}

/// `window.open`: a window that stays the same object while its pages change, seen narrowly from another site.
#[test]
fn windows_that_know_each_other() {
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        tree.world.load = Some(|u| {
            let body = match u {
                "https://exemplu.ro/copil.html" => "<title>copil</title><script>name += '!'; opener.postMessage([sessionStorage.a, name, window === globalThis, window === top], '*'); sessionStorage.a = 2</script>",
                "https://alt.ro/copil.html" => "<script>let r; try { opener.document } catch (e) { r = e.name } opener.postMessage(r, '*')</script>",
                _ => return None,
            };
            Some(Resource { url: String::new(), content_type: "text/html".into(), body: body.into() })
        });
        tree.world.tabs = Some(Vec::new());
        tree.open(
            "<script>const log = []; sessionStorage.a = 1; const w = open('copil.html', 'unu'); let step = 0;\
             onmessage = (e) => { log.push(JSON.stringify(e.data), e.source === w); step++;\
               if (step === 1) { log.push(w.document.title, sessionStorage.a, w.opener === window, open('', 'unu!') === w); w.location = 'https://alt.ro/copil.html'; }\
               if (step === 2) { try { w.document } catch (x) { log.push(x.name) } log.push(w.closed, w.length); w.close(); log.push(w.closed);\
                 setTimeout(() => console.log(log.join(' ')), 50); } };\
             console.log(open('copil.html', '_blank', 'noopener'));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 50_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        let l = lines(&mut p);
        assert_eq!(l, ["null", "Uncaught TypeError: Cannot read properties of null (reading 'postMessage')", "[\"1\",\"unu!\",true,true] true copil 1 true true \"SecurityError\" true SecurityError false 0 true"]);
        // The tab without an opener is still there (its script failed: it has nobody to write to).
        assert_eq!(p.page().world.tabs.as_ref().map(Vec::len), Some(1));
        let id = p.page().world.tabs.as_ref().unwrap()[0].0;
        p.tab_closed(id);
    });
}

/// A page that takes everything through `request`: its own headers, the answers by address (headers, body), and the
/// addresses that were asked for.
fn open_net(headers: &[(&str, &str)], html: &str, answer: impl Fn(&Request) -> Option<(Vec<(&'static str, &'static str)>, &'static str)>) -> (Vec<String>, Vec<String>) {
    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/pagina.html".into();
    tree.world.now_ms = Some(now);
    tree.world.all = true;
    tree.world.styled = true;
    tree.world.headers = headers.iter().map(|h| (h.0.to_string(), h.1.to_string())).collect();
    tree.world.tabs = Some(Vec::new());
    tree.open(html);
    let mut p = Page::new(tree, Limits { max_steps: 50_000_000, ..Limits::default() }).expect("the prelude runs");
    p.load();
    let (mut log, mut asked) = (Vec::new(), Vec::new());
    for _ in 0..50 {
        log.extend(lines(&mut p));
        p.page_mut().world.lines.clear();
        let now: Vec<Request> = p.page_mut().world.requests.drain(..).collect();
        if now.is_empty() {
            break;
        }
        for r in now {
            asked.push(format!("{} {}", r.method, r.url.trim_start_matches("https://exemplu.ro")));
            // (A `#status` among the headers of the answer is its status.)
            let a = answer(&r).map(|(h, b)| Response { status: h.iter().find(|h| h.0 == "#status").map_or(200, |h| h.1.parse().unwrap()), status_text: "OK".into(), headers: h.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), body: b.into() });
            p.response(r.id, a.ok_or_else(|| "no such host".into()));
        }
    }
    (log, asked)
}

/// Content Security Policy: what the site does not allow is neither asked for nor run, and the page is told.
#[test]
fn the_policy_of_a_page() {
    run(|| {
        let policy = "default-src 'self'; script-src 'self' 'nonce-a' 'sha256-k/DQXB/erwBhWpQiHNhJ6pPOWl0Z4TCTH8V2ZjeiG7M='; style-src 'nonce-s'; img-src https://img.ro/poze/; frame-src 'none'; form-action 'self'; report-uri /spune";
        let html = "<script nonce=a>document.addEventListener('securitypolicyviolation', e => console.log('!', e.effectiveDirective, e.blockedURI, e.target.localName ?? 'doc'));</script>\
            <script>console.log('nu')</script><script>console.log('x')</script><script src=a.js></script><script src=https://alt.ro/b.js onerror='console.log(1)'></script>\
            <style>p { color: red }</style><style nonce=s>p { margin: 2px }</style><p id=p style='color: blue'>\
            <iframe src=/cadru.html></iframe><script nonce=a>const i = new Image(); i.src = 'https://img.ro/poze/1.png'; const j = new Image(); j.src = 'https://img.ro/alte/2.png'; j.onerror = () => console.log('fără poză');\
            const s = getComputedStyle(p); console.log(s.color, s.marginLeft); p.style.color = 'green'; console.log(s.color, document.querySelector('script').getAttribute('nonce') === '', document.querySelector('script').nonce);\
            for (const f of [() => eval('1'), () => new Function('return 1')]) try { f(); console.log('?'); } catch (e) { console.log(e.name); }\
            console.log(setTimeout('console.log(2)', 1)); fetch('https://alt.ro/').catch(e => console.log(e.name));\
            const d = document.createElement('div'); d.innerHTML = '<b onclick=\"console.log(3)\">'; document.body.append(d); d.firstChild.click();</script>";
        let (log, asked) = open_net(&[("Content-Security-Policy", policy)], html, |r| match r.url.as_str() {
            "https://exemplu.ro/a.js" => Some((vec![("Content-Type", "text/javascript")], "console.log('a.js')")),
            _ => Some((vec![], "")),
        });
        let said: Vec<&str> = log.iter().map(String::as_str).filter(|l| !l.starts_with("CSP: ") && !l.contains("not found")).collect();
        let has = |x: &str| assert!(said.contains(&x), "{x}: {log:#?}");
        for x in ["x", "a.js", "rgb(0, 0, 0) 2px", "rgb(0, 128, 0) true a", "EvalError", "0", "TypeError", "fără poză", "! script-src-elem inline script", "! script-src-elem https://alt.ro/b.js doc", "! style-src-elem inline style", "! style-src-attr inline p", "! script-src-attr inline b", "! script-src eval doc", "! img-src https://img.ro/alte/2.png doc", "! connect-src https://alt.ro/ doc", "! frame-src https://exemplu.ro/cadru.html doc"] {
            has(x);
        }
        for x in ["nu", "1", "2", "3", "?"] {
            assert!(!said.contains(&x), "{x}: {log:#?}");
        }
        let mut pages: Vec<&str> = asked.iter().map(String::as_str).filter(|a| *a != "POST /spune").collect();
        pages.sort();
        assert_eq!(pages, ["GET /a.js", "GET https://img.ro/poze/1.png"]);
        assert!(asked.iter().any(|a| a == "POST /spune"));
    });
}

/// `upgrade-insecure-requests`, and the pictures of a page brought over https.
#[test]
fn from_http_to_https() {
    let html = "<script>fetch('http://exemplu.ro/a').catch(() => {}); new Image().src = 'http://alt.ro/b.png';</script>";
    assert_eq!(open_net(&[], html, |_| None).1, ["GET https://alt.ro/b.png"]);
    let mut all = open_net(&[("Content-Security-Policy", "upgrade-insecure-requests")], html, |_| None).1;
    all.sort();
    assert_eq!(all, ["GET /a", "GET https://alt.ro/b.png"]);
}

/// Handlers written in pieces of HTML work, wherever the piece comes from.
#[test]
fn handlers_in_pieces_of_html() {
    let mut p = open("<div id=a></div><div id=h></div><script>a.innerHTML = '<b onclick=\"console.log(1)\">x</b>'; a.firstChild.click(); a.insertAdjacentHTML('beforeend', '<i onclick=\"console.log(2)\"></i>'); a.lastChild.click();\
        const r = h.attachShadow({ mode: 'open' }); r.innerHTML = '<u onclick=\"console.log(3)\"></u>'; r.firstChild.click(); const t = document.createElement('template'); t.innerHTML = '<s onclick=\"console.log(4)\"></s>';\
        a.append(t.content.cloneNode(true)); a.lastChild.click(); a.append(new DOMParser().parseFromString('<q onclick=\"console.log(5)\"></q>', 'text/html').body.firstChild); a.lastChild.click();</script>");
    assert_eq!(lines(&mut p), ["1", "2", "3", "4", "5"]);
}

/// `<object>` and `<embed>`: a page with its window, a picture, and what is shown when nothing comes.
#[test]
fn objects_and_embeds() {
    let html = "<object id=o data=o.html><embed src=nu.html></object><embed id=e src=e.txt><object id=l data=lipsa onerror=\"console.log('lipsă')\"><embed id=r src=r.html></object>\
        <script>o.onload = () => console.log(o.contentDocument.title, o.contentWindow.frameElement === o); e.onload = () => console.log(e.getSVGDocument().body.textContent); r.onload = () => console.log('rezerva'); onload = () => console.log('gata', frames.length);</script>";
    let (mut log, mut asked) = open_net(&[], html, |r| match r.url.rsplit('/').next() {
        Some("o.html") => Some((vec![("Content-Type", "text/html")], "<title>obiect</title>")),
        Some("r.html") => Some((vec![("Content-Type", "text/html")], "r")),
        Some("e.txt") => Some((vec![("Content-Type", "text/plain")], "text")),
        _ => None,
    });
    log.sort();
    asked.sort();
    assert_eq!(log, ["gata 3", "lipsă", "obiect true", "rezerva", "text"]);
    assert_eq!(asked, ["GET /e.txt", "GET /lipsa", "GET /o.html", "GET /r.html"]);
}

/// A script waits for the style sheets written before it; `document.write` in a frame gives the frame its `load`.
#[test]
fn sheets_before_scripts_and_written_frames() {
    let html = "<link rel=stylesheet href=a.css><script>console.log(document.styleSheets.length, getComputedStyle(document.body ?? document.documentElement).color);\
        const f = document.createElement('iframe'); document.documentElement.append(f); f.onload = () => console.log('scris', f.contentDocument.body.textContent); f.contentDocument.write('<p>da<script src=b.js></'+'script>'); f.contentDocument.close();</script>";
    let (log, _) = open_net(&[], html, |r| if r.url.ends_with(".css") { Some((vec![("Content-Type", "text/css")], "html { color: red }")) } else { Some((vec![("Content-Type", "text/javascript")], "console.log('b.js')")) });
    assert_eq!(log, ["1 rgb(255, 0, 0)", "b.js", "scris da"]);
}

/// `<body onload>` sees the page; forms and links of an old page are written in its encoding.
#[test]
fn body_handlers_and_old_encodings() {
    let mut p = open("<body onload=\"(() => console.log(typeof document, this === window, event.type))()\"><iframe srcdoc=\"<body onload='parent.postMessage(document.body.localName, `*`)'>\"></iframe><script>onmessage = e => console.log(e.data)</script>");
    let mut l = lines(&mut p);
    l.sort();
    assert_eq!(l, ["body", "object true load"]);

    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/pagina.html".into();
    tree.world.encoding = "ISO-8859-2".into();
    tree.open("<a id=a href='?q=ș ț'></a><form id=f action=cauta accept-charset='nu iso-8859-16'><input name=q value='ă ș€'></form><script>\
        console.log(document.characterSet, a.search, new URL('?é', location).search); const d = new TextDecoder('shift_jis'); console.log(d.decode(Uint8Array.of(0x93), { stream: true }) + d.decode(Uint8Array.of(0xfa, 0x96, 0x7b)));\
        console.log(new TextDecoder('iso-2022-jp').decode(Uint8Array.of(27, 36, 66, 70, 124, 27, 40, 66, 65)), new TextDecoder('gbk').encoding); f.submit();</script>");
    let mut p = Page::new(tree, Limits::default()).expect("the prelude runs");
    p.load();
    assert_eq!(lines(&mut p), ["ISO-8859-2 ?q=%26%23537%3B%20%26%23539%3B ?%C3%A9", "日本", "日A gbk"]);
    assert_eq!(p.page().world.navigations[0].url, "https://exemplu.ro/cauta?q=%E3+%BA%A4");
}

/// A page read as it comes: its scripts run as soon as they are here, whatever cuts the text.
#[test]
fn a_page_in_pieces() {
    let html = "<!doctype html><title>bucăți</title><p id=a>unu &amp; doi</p>\r\n<script>console.log(document.title, a.textContent, document.querySelector('i'), document.readyState)</script><!-- <b> --><i class='x>y'>trei</i><script>console.log(document.querySelector('i').className, document.readyState); onload = () => console.log(document.body.lastChild.data)</script>sfârșit";
    let whole = {
        let mut p = open(html);
        (lines(&mut p), p.page().parser_rest(0))
    };
    assert_eq!(whole.0, ["bucăți unu & doi null loading", "x>y loading", "sfârșit"]);
    let cuts: Vec<usize> = html.char_indices().map(|c| c.0).collect();
    for size in [1, 2, 7, 40] {
        let mut tree = Arbore::new(true);
        tree.world.now_ms = Some(now);
        tree.open_beginning("");
        let mut p = Page::new(tree, Limits::default()).expect("the prelude runs");
        p.load();
        let mut log = lines(&mut p);
        for c in cuts.chunks(size) {
            let end = cuts.get(cuts.iter().position(|x| *x == c[c.len() - 1]).unwrap() + 1).copied().unwrap_or(html.len());
            p.page_mut().parser_feed(0, &html[c[0]..end], end == html.len());
            p.more();
            log.extend(lines(&mut p));
            if html[..end].ends_with("<!-- ") {
                assert_eq!(log.len(), 1);
            }
        }
        assert_eq!(log, whole.0, "pieces of {size}");
    }
}

/// While the parser waits for a script, what comes after it is asked for; and nothing is asked for twice.
#[test]
fn files_asked_for_early() {
    let html = "<link rel=preload as=script href=devreme.js><link rel=modulepreload href=m.js><script src=a.js></script><base href=dosar/><link rel=stylesheet href=s.css><img src=p.png><img loading=lazy src=lenes.png>\
        <template><script src=nu.js></script></template><!-- <script src=nu2.js></script> --><script type=text/plain src=nu3.js></script><script src=b.js></script><script src=/devreme.js></script><script type=module src=/m.js></script>\
        <script>onload = () => console.log(performance.getEntriesByType('resource').map((e) => e.name.split('/').pop() + ' ' + e.initiatorType).sort().join())</script>";
    let first = std::cell::RefCell::new(Vec::new());
    let (log, mut asked) = open_net(&[("Link", "</antet.css>; rel=preload; as=style")], html, |r| {
        let name = r.url.rsplit('/').next().unwrap().to_string();
        first.borrow_mut().push(name.clone());
        Some(match name.as_str() {
            "s.css" | "antet.css" => (vec![("Content-Type", "text/css")], "p { color: red }"),
            "p.png" | "lenes.png" => (vec![("Content-Type", "image/png")], "x"),
            "a.js" => (vec![("Content-Type", "text/javascript")], "console.log('a', document.images.length)"),
            "b.js" => (vec![("Content-Type", "text/javascript")], "console.log('b', document.images.length)"),
            _ => (vec![("Content-Type", "text/javascript")], "console.log(import.meta ? 1 : 2)"),
        })
    });
    let order = first.into_inner();
    let before = |a: &str, b: &str| assert!(order.iter().position(|x| x == a).unwrap() < order.iter().position(|x| x == b).unwrap(), "{a} {b}: {order:?}");
    before("antet.css", "a.js");
    before("devreme.js", "a.js");
    asked.sort();
    assert_eq!(asked, ["GET /a.js", "GET /antet.css", "GET /devreme.js", "GET /dosar/b.js", "GET /dosar/lenes.png", "GET /dosar/p.png", "GET /dosar/s.css", "GET /m.js"]);
    assert!(order[..7].contains(&"b.js".to_string()) && !order[..7].contains(&"lenes.png".to_string()), "{order:?}");
    assert_eq!(log[0], "a 0");
    assert!(log.contains(&"b 2".to_string()), "{log:?}");
    assert_eq!(log.last().map(String::as_str), Some("a.js script,antet.css link,b.js script,devreme.js link,lenes.png img,m.js link,p.png img,s.css link"));
}

/// A page kept for Back stands still, with its frames, and goes on as it was; one that talks to somebody is not kept.
#[test]
fn pages_kept_for_back() {
    let mut p = open("<iframe srcdoc=\"<script>setTimeout(() => parent.postMessage('cadru', '*'), 5000)</script>\"></iframe><script>\
        for (const t of ['pagehide', 'pageshow', 'unload']) addEventListener(t, e => console.log(t, e.persisted));\
        onmessage = e => console.log(e.data, performance.now() - from > 60000); const from = performance.now(); setTimeout(() => console.log('ceas'), 3000)</script>");
    // (Only what is due now.)
    while p.next_timer().is_some_and(|t| t <= 100.0) {
        pass(p.next_timer().unwrap().ceil() as u64);
        p.run_timer();
    }
    assert!(p.freeze());
    assert_eq!(p.next_timer(), None);
    pass(100_000);
    assert!(!p.run_timer());
    let mut log: Vec<String> = p.page_mut().world.lines.drain(..).collect();
    p.thaw();
    // The rest of the time is what was left of it.
    assert!(p.next_timer().is_some_and(|t| t > 1000.0 && t <= 3000.0), "{:?}", p.next_timer());
    log.extend(lines(&mut p));
    assert_eq!(log, ["pageshow false", "pagehide true", "pageshow true", "ceas", "cadru true"]);
    assert!(p.freeze());
    p.thaw();
    p.run_script("new WebSocket('wss://exemplu.ro/')", "").unwrap();
    p.page_mut().world.lines.clear();
    assert!(!p.freeze());
    assert!(p.page().world.lines.is_empty());

    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/pagina.html".into();
    tree.world.now_ms = Some(now);
    tree.world.headers = vec![("Cache-Control".into(), "private, no-store".into())];
    tree.open("<p>");
    let mut p = Page::new(tree, Limits::default()).expect("the prelude runs");
    p.load();
    lines(&mut p);
    assert!(!p.freeze());
}

/// What sites ask about the times of the page, the old way and the new one; and `navigator.locks`.
#[test]
fn times_and_locks() {
    let (log, _) = open_net(&[("Server-Timing", "db;dur=5;desc=\"baza\"")], "<script>\
        const t = performance.timing, n = performance.getEntriesByType('navigation')[0];\
        new PerformanceObserver(l => console.log(l.getEntries().map(e => e.entryType).join())).observe({ type: 'navigation', buffered: true });\
        onload = () => setTimeout(() => console.log(t.navigationStart > 0, t.navigationStart <= t.responseEnd, t.domLoading <= t.domInteractive, t.domInteractive <= t.domComplete, t.domComplete <= t.loadEventEnd, performance.navigation.type, n.type, n.name, n.duration === n.loadEventEnd, n.serverTiming[0].description));\
        try { performance.mark('navigationStart') } catch (e) { console.log(e.name) }\
        navigator.locks.request('x', async (l) => { console.log(l.name, l.mode); await new Promise(r => setTimeout(r, 50)); console.log('gata'); return 1 }).then(v => console.log('rezultat', v));\
        navigator.locks.request('x', { ifAvailable: true }, l => console.log('liber', l));\
        navigator.locks.request('x', { mode: 'shared' }, () => console.log('al doilea'));</script>", |_| None);
    let mut sorted = log.clone();
    sorted.sort();
    let mut want = vec!["SyntaxError", "x exclusive", "liber null", "gata", "rezultat 1", "al doilea", "navigation", "true true true true true 0 navigate https://exemplu.ro/pagina.html true baza"];
    want.sort();
    assert_eq!(sorted, want);
    let at = |x: &str| log.iter().position(|l| l == x).unwrap();
    assert!(at("x exclusive") < at("liber null") && at("gata") < at("al doilea"), "{log:?}");
}

/// `innerText` gives what is seen; properties follow the attributes by the rules of the standard; `:dir()`.
#[test]
fn seen_text_and_reflected_attributes() {
    let mut p = open("<div id=a>  unu <b> doi</b><br> trei <p>patru</p><span hidden>nu</span>cinci<script>1</script><table><tr><td>a<td>b<tr><td>c</table></div>\
        <form id=f method=POST enctype=x><input id=i maxlength=' 12x' size=0 dir=auto value='שלום'><textarea id=t rows=-1></textarea></form><p id=d translate=no data-to-string=5><i>x</i></p><script>\
        console.log(JSON.stringify(a.innerText)); console.log(f.method, f.enctype, i.maxLength, i.size, t.rows, t.cols, i.dir, i.matches(':dir(rtl)'), d.matches(':dir(rtl)'));\
        try { i.maxLength = -5 } catch (e) { console.log(e.name) } t.rows = 0; d.firstChild.outerText = 'u\\nv'; console.log(t.getAttribute('rows'), d.innerHTML, d.translate, d.dataset.toString, document.body.translate);</script>");
    assert_eq!(lines(&mut p), [r#""unu doi\ntrei\n\npatru\n\ncinci\na\tb\nc""#, "post application/x-www-form-urlencoded 12 20 2 20 auto true false", "IndexSizeError", "2 u<br>v false 5 true"]);
}

/// Workers of a page brought without https, where some things are missing, begin too.
#[test]
fn workers_of_plain_http() {
    let mut tree = Arbore::new(true);
    tree.world.url = "http://exemplu.ro/".into();
    tree.world.now_ms = Some(now);
    tree.open("<script>const w = new Worker(URL.createObjectURL(new Blob(['postMessage([isSecureContext, typeof navigator.locks])']))); w.onmessage = e => console.log(isSecureContext, typeof navigator.locks, e.data.join())</script>");
    let mut p = Page::new(tree, Limits::default()).expect("the prelude runs");
    p.load();
    assert_eq!(lines(&mut p), ["false undefined false,undefined"]);
}

/// A worker shows only what is its own: what the prelude no longer makes there (part 268) is not missed.
#[test]
fn worker_globals_only_their_own() {
    let mut p = open("<script>const w = new Worker(URL.createObjectURL(new Blob([\"postMessage([typeof HTMLElement, typeof SVGLength, 'onclick' in self, typeof onmessage, typeof indexedDB, typeof OffscreenCanvas, typeof AudioContext, typeof new DOMMatrix().a, Object.getOwnPropertyNames(self).filter((k) => /^(SVG|HTML|on)/.test(k)).length].join())\"]))); w.onmessage = (e) => console.log(e.data)</script>");
    assert_eq!(lines(&mut p), ["undefined,undefined,false,object,object,function,undefined,number,9"]);
}

/// The names that most pages never use wait behind a getter and a setter of the engine (part 320): the same shape as
/// before, the part made at the first read or write.
#[test]
fn lazy_names_made_by_the_engine() {
    let mut p = open("<script>const d = Object.getOwnPropertyDescriptor(window, 'AudioContext'), l = [typeof d.get, d.get.name, d.get.length, d.set.name, d.set.length, d.enumerable, d.configurable, 'AudioContext' in window, Object.keys(window).includes('AudioContext')];\
        l.push(typeof AudioContext, typeof Object.getOwnPropertyDescriptor(window, 'AudioContext').value, typeof OfflineAudioContext); window.WebGLBuffer = 5; l.push(WebGLBuffer, typeof WebGLTexture, typeof indexedDB, typeof IDBFactory); console.log(l.join())</script>");
    assert_eq!(lines(&mut p), ["function,get,0,set,1,false,true,true,false,function,function,function,5,function,object,function"]);
}

/// The hash that an import map gives for a file counts for `import` too; each window has a map of its own.
#[test]
fn import_map_hashes() {
    let mut p = open("<script type=importmap>{\"imports\": {\"x\": \"data:text/javascript,export default 'bun'\"}, \"integrity\": {\"https://exemplu.ro/a.js\": \"sha256-AAAA\", \"data:text/javascript,export default 1\": \"sha256-AAAA\"}}</script>\
        <script type=module src=a.js></script><script type=module>import 'data:text/javascript,export default 1'; console.log('nu')</script>\
        <script>onmessage = e => console.log(e.data)</script>\
        <iframe srcdoc=\"<script>import('x').then(() => parent.postMessage('a', '*'), e => parent.postMessage(e.name, '*'))</script>\"></iframe>\
        <script type=module>for (const u of ['https://exemplu.ro/a.js', 'data:text/javascript,export default 1']) await import(u).catch(e => console.log(e.name)); console.log((await import('x')).default)</script>");
    let mut l = lines(&mut p);
    l.retain(|x| !x.contains("not found"));
    l.sort();
    assert_eq!(l, ["TypeError", "TypeError", "TypeError", "bun"]);
}

/// Forms, pictures and frames with a name are properties of the document, but never hide what it always has.
#[test]
fn names_on_the_document() {
    let mut p = open("<form name=f></form><form name=forms></form><img name=p id=q><img id=r><object id=o></object><iframe name=c></iframe><script>\
        const d = document, l = []; l.push(d.f === d.querySelector('form'), d.forms.length, d.q === d.p, 'r' in d, d.o.localName, d.c === frames[0], 'f' in d, 'g' in d, d.g);\
        l.push(Object.getOwnPropertyNames(d).join(), Object.keys(d).includes('f'), Object.hasOwn(d, 'f'), Object.hasOwn(d, 'forms'));\
        const g = d.createElement('form'); g.name = 'f'; d.body.append(g); l.push(d.f.length, d.f === d.f); g.remove(); d.querySelector('form').remove(); l.push(typeof d.f); d.f = 5; l.push(d.f); console.log(l.join(' '))</script>");
    assert_eq!(lines(&mut p), ["true 2 true false object true true false  location,f,q,p,o,c false true false 2 true undefined 5"]);
}

/// The first picture waits for the body, for `<link rel=expect>` and for what says `blocking=render`.
#[test]
fn drawing_waits() {
    let mut p = open("<head><link rel=expect href=#b blocking=render><script>requestAnimationFrame(() => console.log(!!document.getElementById('b')))</script></head><p id=a><script>console.log('a')</script><p id=b>b</p>");
    assert!(p.may_paint());
    p.painted(true);
    p.painted(true);
    p.run_script("console.log(performance.getEntriesByType('paint').map(e => e.name).join())", "").unwrap();
    assert_eq!(lines(&mut p), ["a", "first-paint,first-contentful-paint", "true"]);
}

/// `<canvas>`: what scripts draw, read back, and what the page engine gets to show.
#[test]
fn drawing_on_a_canvas() {
    let mut p = open("<canvas id=c width=20 height=10></canvas><script>\
        const x = c.getContext('2d'), at = (i, j) => x.getImageData(i, j, 1, 1).data.join(); const l = [];\
        l.push(c.getContext('2d') === x, c.getContext('webgl'), x.fillStyle, x.font);\
        x.fillStyle = 'rgb(255 0 0 / 50%)'; l.push(x.fillStyle); x.fillRect(0, 0, 10, 10); l.push(at(5, 5), at(15, 5));\
        x.fillStyle = 'nu'; x.fillStyle = 'HSL(240, 100%, 50%)'; l.push(x.fillStyle); x.beginPath(); x.arc(15, 5, 4, 0, 7); x.fill(); l.push(at(15, 5), at(11, 1), x.isPointInPath(15, 5), x.isPointInPath(10, 0));\
        const g = x.createLinearGradient(0, 0, 20, 0); g.addColorStop(0, '#000'); g.addColorStop(1, '#fff'); x.save(); x.fillStyle = g; x.globalCompositeOperation = 'copy'; x.fillRect(0, 0, 20, 10); x.restore(); l.push(at(0, 0), at(19, 9));\
        x.setTransform(2, 0, 0, 2, 0, 0); x.clearRect(0, 0, 1, 1); l.push(at(1, 1), at(2, 2) !== '0,0,0,0', x.getTransform().a);\
        x.resetTransform(); x.lineWidth = 2; x.strokeStyle = 'lime'; x.stroke(new Path2D('M0 5h20')); l.push(at(10, 4), at(10, 5)); x.putImageData(new ImageData(new Uint8ClampedArray([1, 2, 3, 255]), 1), 3, 3); l.push(at(3, 3));\
        const o = new OffscreenCanvas(2, 2), y = o.getContext('2d'); y.fillStyle = '#123456'; y.fillRect(0, 0, 2, 2); x.drawImage(o, 0, 0, 4, 4); l.push(at(3, 3));\
        l.push(c.toDataURL().slice(0, 22), atob(c.toDataURL().slice(22)).length > 60, x.measureText('ab').width); c.width = 4; l.push(at(0, 0), x.lineWidth); x.fillRect(0, 0, 1, 1); console.log(l.join(' '))</script>");
    assert_eq!(lines(&mut p), ["true  #000000 10px sans-serif rgba(255, 0, 0, 0.5) 255,0,0,128 0,0,0,0 #0000ff 0,0,255,255 0,0,0,0 true false 6,6,6,255 249,249,249,255 0,0,0,0 true 2 0,255,0,255 0,255,0,255 1,2,3,255 18,52,86,255 data:image/png;base64, true 10 0,0,0,0 1"]);
    let changed = p.canvases_changed();
    assert_eq!(changed.len(), 1);
    assert!(p.canvases_changed().is_empty());
    let (w, h, px) = p.canvas(changed[0]).expect("it is drawn on");
    assert_eq!((w, h, px[0], px[1]), (4, 10, [0, 0, 0, 255], [0; 4]));
}

/// Nothing that a script asks of a canvas can bring the engine down.
#[test]
fn strange_drawings() {
    let mut p = open("<canvas id=c width=50 height=50></canvas><script>\
        const x = c.getContext('2d'), odd = [NaN, Infinity, -Infinity, 1e308, -1e308, 1e-308, 0, -1, 1e15, 0.1, 49.99, 2 ** 31, -(2 ** 31)]; let n = 0; const r = () => odd[(n = (n * 7 + 3) % 101) % odd.length];\
        const f = ['moveTo', 'lineTo', 'quadraticCurveTo', 'bezierCurveTo', 'arc', 'arcTo', 'ellipse', 'rect', 'roundRect', 'fillRect', 'strokeRect', 'clearRect', 'scale', 'rotate', 'translate', 'transform', 'setTransform', 'stroke', 'fill', 'clip', 'save', 'restore', 'isPointInPath', 'isPointInStroke', 'setLineDash', 'fillText'];\
        for (let i = 0; i < 4000; i++) { const k = f[(i * 11) % f.length]; try { if (k === 'setLineDash') x[k]([r(), r(), r()]); else if (k === 'fillText') x[k]('a', r(), r()); else x[k](...['stroke', 'fill', 'clip', 'save', 'restore'].includes(k) ? [] : [r(), r(), r(), r(), r(), r(), r(), r()].slice(0, x[k].length || 2)); } catch (e) {}\
          if (i % 50 === 0) { x.resetTransform(); x.beginPath(); x.lineWidth = r(); x.shadowBlur = i % 500 ? 0 : r(); x.shadowColor = 'red'; x.shadowOffsetX = r(); x.lineCap = ['round', 'square', 'butt'][i % 3]; x.lineJoin = ['round', 'miter', 'bevel'][i % 3]; x.globalCompositeOperation = ['copy', 'xor', 'hue', 'lighter'][i % 4]; } }\
        for (const [w, h] of [[0, 0], [1e9, 1e9], [4294967295, 1], [65535, 65535]]) { const o = new OffscreenCanvas(w, h), y = o.getContext('2d'); y.fillRect(0, 0, 10, 10); try { x.drawImage(o, 0, 0) } catch (e) {} try { y.getImageData(0, 0, 2e9, 2e9) } catch (e) {} }\
        for (const d of ['M', 'M1', 'M1 1a1 1 0 112 2', 'M0 0A0 0 0 0 0 1 1z', 'M0,0L1e999,1', 'M0 0' + 'l1 1'.repeat(5000), 'é']) x.fill(new Path2D(d)); console.log('gata')</script>");
    assert_eq!(lines(&mut p), ["gata"]);
}

/// Fonts asked for by scripts, and those of the sheets as scripts see them; the filters of a canvas.
#[test]
fn fonts_and_filters() {
    let font = "\u{0}\u{1}\u{0}\u{0}".to_string() + &"x".repeat(200);
    let font: &'static str = Box::leak(font.into_boxed_str());
    let (log, asked) = open_net(&[], "<style>@font-face { font-family: 'Unu Doi'; src: local('Nu'), url(/unu.ttf); font-weight: bold }</style><script>\
        const a = new FontFace('Trei', 'url(trei.ttf)', { weight: '300' }), b = new FontFace('Rea', 'nimic'), c = new FontFace('Patru', 'url(lipsa.ttf)');\
        console.log(document.fonts.size, a.status, a.weight, b.status, [...document.fonts][0].weight, document.fonts.check('12px Trei'));\
        b.loaded.catch(e => console.log(e.name)); document.fonts.add(a); document.fonts.add(c); console.log(document.fonts.check('12px Trei'), document.fonts.size);\
        document.fonts.load('bold 12px \"unu doi\"').then(l => console.log('foaie', l.length, l[0].status)); a.load().then(f => console.log(f === a, document.fonts.check('12px Trei'))); c.load().catch(e => console.log(e.name, c.status));\
        document.fonts.onloadingerror = e => console.log(e.type, e.fontfaces.length); document.fonts.load('12').catch(e => console.log(e.name));</script>", move |r| match r.url.as_str() {
        "https://exemplu.ro/unu.ttf" | "https://exemplu.ro/trei.ttf" => Some((vec![("Content-Type", "font/ttf")], font)),
        _ => None,
    });
    let mut l = log.clone();
    l.sort();
    assert_eq!(l, ["1 unloaded 300 error bold true", "NetworkError error", "SyntaxError", "SyntaxError", "false 3", "foaie 1 loaded", "loadingerror 1", "true true"]);
    assert_eq!(asked.len(), 3, "{asked:?}");

    let mut p = open("<canvas id=c width=9 height=9></canvas><script>const x = c.getContext('2d'), at = (i, j) => [...x.getImageData(i, j, 1, 1).data]; x.fillStyle = '#204060';\
        x.filter = 'invert(1) opacity(50%)'; x.fillRect(0, 0, 3, 3); console.log(at(1, 1).join(), x.filter); x.filter = 'blur(2)'; x.filter = 'drop-shadow(3px 3px red)'; x.fillRect(4, 4, 1, 1); console.log(at(4, 4).join(), at(7, 7).join());\
        x.filter = 'none'; x.filter = 'blur(1px)'; x.clearRect(0, 0, 9, 9); x.fillStyle = '#000'; x.fillRect(4, 4, 1, 1); const s = at(4, 4)[3]; console.log(s > 20 && s < 60, at(5, 4)[3] > 5, at(0, 0)[3]);</script>");
    assert_eq!(lines(&mut p), ["223,191,159,128 invert(1) opacity(50%)", "32,64,96,255 255,0,0,255", "true true 0"]);
}

/// `element.animate()`: the style of each moment, the end of the animation and what it tells.
#[test]
fn animations_of_scripts() {
    let mut p = open("<style>#d { width: 10px }</style><div id=d></div><script>\
        const a = d.animate([{ opacity: 0, transform: 'translateX(0px)' }, { opacity: 1, transform: 'translateX(100px)' }], { duration: 160, easing: 'steps(2)', fill: 'forwards', id: 'x' }), s = getComputedStyle(d);\
        console.log(a.playState, a.pending, a.id, document.getAnimations().length, a.effect.getKeyframes().map(k => k.computedOffset).join());\
        a.onfinish = e => console.log('gata', e.currentTime, s.opacity, s.transform); a.finished.then(x => console.log('promis', x === a, a.playState));\
        const b = d.animate({ width: ['10px', '2em'], color: ['red', 'rgb(0 0 255)'] }, 1000); b.pause(); b.currentTime = 500; console.log(s.width, s.color, b.playState); b.cancel(); console.log(b.playState, document.getAnimations()[0] === a);\
        b.oncancel = () => console.log('oprit'); try { d.animate({}, { duration: -1 }) } catch (e) { console.log(e.name) } try { d.animate(null, { easing: 'nu' }) } catch (e) { console.log(e.name) }</script>");
    assert_eq!(lines(&mut p), ["running true x 1 0,1", "21px rgb(128, 0, 128) paused", "idle true", "TypeError", "TypeError", "oprit", "promis true finished", "gata 160 1 matrix(1, 0, 0, 1, 100, 0)"]);
    let shown = p.page_mut().world.animated.drain(..).map(|x| x.1).collect::<Vec<_>>();
    assert_eq!(shown.first().map(String::as_str), Some("opacity: 0; transform: translateX(0px)"));
    assert!(shown.iter().any(|s| s == "opacity: 0.5; transform: translateX(50px)"));
    assert_eq!(shown.last().map(String::as_str), Some("opacity: 1; transform: translateX(100px)"));
}

/// `!important` is over animations, not over transitions; a hex escape in a name; what was cancelled is told first.
#[test]
fn important_over_animations() {
    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/pagina.html".into();
    tree.world.now_ms = Some(now);
    tree.world.styled = true;
    tree.open("<style>@keyframes xyz { to { left: 5px } } #d { color: rgb(0, 128, 0) !important; background-color: white }</style><div id=d></div><div id=c></div><script>\
        const s = getComputedStyle(d), a = d.animate([{ color: 'red', backgroundColor: 'black' }, { color: 'blue', backgroundColor: 'black' }], 100000);\
        console.log(s.color, s.backgroundColor); a.effect.setKeyframes([{ color: 'red' }, { color: 'red' }]); console.log(s.color, s.backgroundColor);\
        c.style.animation = 'x\\\\79 z 100s paused'; console.log(c.getAnimations()[0]?.animationName);\
        const told = []; for (const t of ['animationstart', 'animationcancel']) c.addEventListener(t, () => told.push(t));\
        requestAnimationFrame(() => requestAnimationFrame(() => { d.append(c); setTimeout(() => console.log(told.slice(0, 2).join()), 200); }));</script>");
    let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
    p.load();
    assert_eq!(lines(&mut p), ["rgb(0, 128, 0) rgb(0, 0, 0)", "rgb(0, 128, 0) rgb(255, 255, 255)", "xyz", "animationstart,animationcancel"]);
    assert!(!p.page_mut().world.animated.iter().any(|x| x.1.split(';').any(|d| d.trim().starts_with("color:"))));
}

/// View transitions: the names in the style, the pseudo-elements with the sheet of the browser, their animations, the end.
#[test]
fn view_transitions() {
    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/pagina.html".into();
    tree.world.now_ms = Some(now);
    (tree.world.styled, tree.world.laid) = (true, true);
    tree.open("<style>#t { width: 10px; height: 10px; view-transition-name: tinta } ::view-transition-group(tinta) { animation-duration: 40ms }</style><div id=t></div><script>\
        const g = (x, k) => getComputedStyle(document.documentElement, x)[k]; t.style.viewTransitionName = 'default'; console.log(t.style.viewTransitionName === '', g('::view-transition', 'position'), g('::view-transition-group(root)', 'animationDuration'));\
        const v = document.startViewTransition(() => { t.style.width = '20px'; }); v.ready.then(() => { const l = document.getAnimations().map(a => a.effect.pseudoElement + ' ' + a.animationName); console.log(l.length, l[0], g('::view-transition-group(tinta)', 'width'), t.getBoundingClientRect().width); });\
        v.finished.then(() => console.log('gata', document.activeViewTransition, document.getAnimations().length));</script>");
    let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
    p.load();
    assert_eq!(lines(&mut p), ["true absolute 0.25s", "10 ::view-transition-group(root) -ua-view-transition-group-anim-root 10px 20", "gata null 0"]);
}

/// `@view-transition`: its descriptors, what is wrong left out, the rule as text.
#[test]
fn view_transition_rule() {
    let mut p = open("<style>@layer a, b; @layer b { @view-transition { navigation: auto; types: x y } } @view-transition { navigation: nu; types: none } @view-transition x {}</style><script>\
        const r = document.styleSheets[0].cssRules; console.log(r.length, r[1].cssRules[0].cssText, r[2].cssText, r[2].navigation === '', r[2].types.length, r[1].cssRules[0].types.join(), r[2].type);\
        const t = new CSSStyleSheet(); t.replaceSync('@view-transition { types: a -ua-b }'); console.log(t.cssRules[0].cssText, t.cssRules[0] instanceof CSSViewTransitionRule);</script>");
    assert_eq!(lines(&mut p), ["3 @view-transition { navigation: auto; types: x y; } @view-transition { types: none; } true 0 x,y 0", "@view-transition { } true"]);
}

/// SVG seen from scripts: lengths, lists, transforms, boxes, paths, matrices; a link in a picture.
#[test]
fn svg_objects() {
    let mut p = open("<svg id=s width=200 height=100 viewBox='0 0 100 50'><g id=g transform='translate(10 20) scale(2)'><rect id=r x='10%' y=5 width=20 height=30 /></g><path id=p d='M0 0H30V40'/><circle id=c r=10 />\
        <a id=a xlink:href='#sus'><text id=t>ab</text></a></svg><script>\
        const b = (x) => [x.x, x.y, x.width, x.height].join(), m = r.getCTM(), l = r.x.baseVal;\
        console.log(r instanceof SVGRectElement, l.value, l.unitType, l.valueAsString, b(r.getBBox()), b(g.getBBox())); l.convertToSpecifiedUnits(SVGLength.SVG_LENGTHTYPE_PX); console.log(r.getAttribute('x'));\
        console.log([m.a, m.d, m.e, m.f].join(), p.getTotalLength(), b({ ...{ width: 0, height: 0 }, x: p.getPointAtLength(50).x, y: p.getPointAtLength(50).y }), Math.abs(c.getTotalLength() - 62.8318) < 0.01, c.isPointInFill({ x: 9 }), c.isPointInFill({ x: 11 }));\
        const v = g.transform.baseVal; v.getItem(0).setTranslate(1, 2); v.appendItem(s.createSVGTransform()); console.log(g.getAttribute('transform'), v.length, v.consolidate().type, v.length);\
        s.viewBox.baseVal.width = 7; console.log(s.getAttribute('viewBox'), a.href.baseVal, t.ownerSVGElement === s, t.getNumberOfChars(), 'fill' in s.style, p.getPathData().map((x) => x.type).join(''));\
        try { r.x.animVal.value = 3; } catch (e) { console.log(e.name); } try { v.getItem(9); } catch (e) { console.log(e.name); } onhashchange = () => console.log(location.hash); a.dispatchEvent(new MouseEvent('click', { bubbles: true }));</script>");
    assert_eq!(
        lines(&mut p),
        [
            "true 10 2 10% 10,5,20,30 10,5,20,30", "10px", "4,4,20,40 70 30,20,0,0 true true false", "translate(1 2) scale(2) matrix(1 0 0 1 0 0) 3 1 1", "0 0 7 50 #sus true 2 true MHV",
            "NoModificationAllowedError", "IndexSizeError", "#sus"
        ]
    );
}

/// `<animate>`, `<set>`, `<animateMotion>`: the values of each moment, the events, and what the page engine gets.
#[test]
fn svg_animations() {
    let mut p = open("<svg id=s><rect id=r x=10 width=5 height=5><animate id=a attributeName=x from=0 to=100 dur=1s fill=freeze onend=\"console.log('gata')\" /><set id=b attributeName=fill to=red begin='a.end+1s' dur=2s />\
        <animateTransform attributeName=transform type=rotate values='0;90' dur=2s repeatCount=indefinite /></rect><circle id=c r=2><animateMotion path='M0 0H100' dur=4s /></circle></svg><script>onload = () => {\
        s.pauseAnimations(); a.addEventListener('beginEvent', (e) => console.log(e.type, e.detail)); const now = () => [r.x.animVal.value, r.x.baseVal.value, getComputedStyle(r).fill, r.transform.animVal[0].angle, c.getCTM().e].join(' ');\
        for (const t of [0.5, 1.5, 2.5, 5, 0]) { s.setCurrentTime(t); console.log(t, now()); } console.log(b.getStartTime(), a.getSimpleDuration(), b.targetElement === r, s.animationsPaused()); r.remove(); c.remove(); };</script>");
    assert_eq!(
        lines(&mut p),
        [
            "0.5 50 10 rgb(0, 0, 0) 22.5 12.5", "1.5 100 10 rgb(0, 0, 0) 67.5 37.5", "2.5 100 10 rgb(255, 0, 0) 22.5 62.5", "5 100 10 rgb(0, 0, 0) 45 0", "0 0 10 rgb(0, 0, 0) 0 0", "2 1 true true", "beginEvent 0", "gata",
            "beginEvent 0"
        ]
    );
    let moved: Vec<String> = p.page_mut().world.moved.drain(..).map(|x| format!("{}={}", x.1, x.2.unwrap_or_default())).collect();
    for want in ["x=50", "transform=rotate(22.5 0 0)", "transform=matrix(1 0 0 1 12.5 0)", "x="] {
        assert!(moved.iter().any(|m| m == want), "{want}: {moved:?}");
    }
}

/// Nothing that is written in a picture, or asked of it, can bring the engine down or keep it busy for ever.
#[test]
fn strange_pictures() {
    let mut p = open("<svg id=s></svg><script>const ns = s.namespaceURI, odd = ['', 'NaN', '1e999', '-1e38', '1e-45', '0', '50%', '3em', 'M0 0A0 0 0 0 0 1 1z', 'M', '1;2;;', 'translate(', 'rotate(1e30)', '0 0 0 0', '1,', ',', 'url(#x)', '#x', 'x.begin', 'x.end+0s', 'indefinite', '0s;1ms;x.end', 'inherit', 'auto', 'é', '1 2 3 4 5 6 7'];\
        const tags = ['rect', 'circle', 'ellipse', 'line', 'polygon', 'path', 'text', 'tspan', 'textPath', 'use', 'image', 'g', 'svg', 'marker', 'animate', 'set', 'animateMotion', 'animateTransform', 'linearGradient', 'feConvolveMatrix'], attrs = ['x', 'y', 'width', 'height', 'r', 'rx', 'cx', 'd', 'points', 'transform', 'viewBox', 'preserveAspectRatio', 'href', 'begin', 'end', 'dur', 'repeatCount', 'from', 'to', 'by', 'values', 'keyTimes', 'path', 'attributeName', 'orient', 'rotate', 'textLength', 'order', 'stroke-width', 'id'];\
        let n = 1; const r = (l) => l[(n = (n * 1103515245 + 12345) % 2147483648) % l.length]; let at = s;\
        for (let i = 0; i < 300; i++) { const e = document.createElementNS(ns, r(tags)); for (let k = 0; k < 5; k++) e.setAttribute(r(attrs), r(odd)); if (i % 3 === 0) e.setAttribute('attributeName', r(attrs)); if (i % 5 === 0) e.id = 'x'; e.textContent = 'ab'; r([s, at]).append(e); if (e.parentNode.localName !== 'animate' && i % 7) at = e.localName === 'g' ? e : at;\
          for (const f of ['getBBox', 'getCTM', 'getScreenCTM', 'getTotalLength', 'getNumberOfChars', 'getStartTime', 'beginElement', 'endElement', 'getPathData']) try { e[f]?.(); } catch (x) { if (!(x instanceof DOMException)) console.log(f, x.message); } for (const k of ['x', 'width', 'transform', 'points', 'orderX', 'viewBox', 'orientAngle']) { const v = e[k]?.animVal ?? e[k]; try { v?.length && v[0]; v?.value; e[k]?.baseVal?.appendItem?.(s.createSVGLength()); } catch (x) { if (!(x instanceof DOMException) && x.name !== 'TypeError') console.log(k, x.message); } } }\
        s.pauseAnimations(); for (const t of [0, 1, 1e9, 0.5, 3e38, 2]) s.setCurrentTime(t); console.log('gata'); s.remove();</script>");
    assert_eq!(lines(&mut p), ["gata"]);
}

/// What fields hold: cleaned values, steps, limits, groups of radio buttons, lists, names on the form, the selection in a text.
#[test]
fn form_fields() {
    let mut p = open("<form id=f><input id=n type=number min=2 max=9 step=3 value=5><input id=d type=date value=2026-12-17><input id=w type=week value=2026-W51><input id=c type=color value=Red>\
        <input id=r type=range min=0 max=10 step=4 value=7><input type=radio name=g id=a checked><input type=radio name=g id=b><select name=s id=s><option>unu<option value=2 selected>doi</select>\
        <input id=e type=email value=' x@y.ro ' required><input id=t value=salut></form><script>\
        const out = (...a) => console.log(a.join(' ')); n.stepUp(); out(n.value, n.validity.valid, n.valueAsNumber); n.stepUp(); out(n.value); n.value = '7'; out(n.validity.stepMismatch, n.matches(':invalid')); n.value = 'abc'; out(n.value === '');\
        out(d.valueAsNumber, d.valueAsDate.toISOString()); d.stepDown(17); out(d.value); d.value = '2026-02-30'; out(d.value === ''); out(w.valueAsDate.toISOString().slice(0, 10)); out(c.value); out(r.value); r.value = 99; out(r.value);\
        b.checked = true; out(a.checked, f.g.value, f.g.length); s.selectedIndex = -1; out(s.value === '', s.selectedOptions.length); s[0].selected = true; out(f.s.value, f[0] === n, f.elements.e === e, 'e' in f);\
        out(e.value, f.checkValidity()); e.value = 'nu'; out(e.validationMessage !== '', f.checkValidity(), f.matches(':invalid')); t.setSelectionRange(1, 3, 'backward'); t.setRangeText('XYZ'); out(t.value, t.selectionStart, t.selectionEnd, t.selectionDirection);\
        try { n.selectionStart = 1; } catch (x) { out(x.name, n.selectionStart); } t.type = 'number'; out(t.value === ''); f.reset(); out(a.checked, b.checked, s.value); try { w.stepUp(); n.type = 'text'; n.stepUp(); } catch (x) { out(w.value, x.name); }</script>");
    assert_eq!(
        lines(&mut p),
        [
            "8 true 8", "8", "true true", "true", "1797465600000 2026-12-17T00:00:00.000Z", "2026-11-30", "true", "2026-12-14", "#ff0000", "8", "8", "false on 2", "true 0", "unu true true true", "x@y.ro true", "true false true",
            "sXYZut 1 4 none", "InvalidStateError ", "true", "true false 2", "2026-W52 InvalidStateError"
        ]
    );
}

/// Writing straight into the page: keys, Enter, Backspace, commands, undo; `beforeinput` can stop it.
#[test]
fn writing_in_the_page() {
    let mut p = open("<div id=h contenteditable><p>ab</p></div><input id=i><script>let no = false; h.addEventListener('beforeinput', (e) => { if (no) e.preventDefault(); console.log(e.inputType, e.data, e.getTargetRanges().length); });\
        h.addEventListener('input', () => console.log(h.innerHTML)); h.focus(); getSelection().setPosition(h.firstChild.firstChild, 2);</script>");
    for k in ["c", "Enter", "d", "Backspace", "Backspace"] {
        p.key(true, k, "");
        p.key(false, k, "");
    }
    p.run_script("no = true", "t").unwrap();
    p.key(true, "x", "");
    p.run_script("no = false; getSelection().setBaseAndExtent(h.firstChild.firstChild, 0, h.firstChild.firstChild, 1); console.log(document.execCommand('bold'), document.queryCommandState('bold')); document.execCommand('insertUnorderedList'); document.execCommand('undo'); console.log(h.isContentEditable, document.execCommand('nimic'))", "t").unwrap();
    assert_eq!(
        lines(&mut p),
        [
            "insertText c 1", "<p>abc</p>", "insertParagraph null 1", "<p>abc</p><p><br></p>", "insertText d 1", "<p>abc</p><p>d</p>", "deleteContentBackward null 1", "<p>abc</p><p><br></p>", "deleteContentBackward null 1", "<p>abc</p>",
            "insertText x 1", "<p><b>a</b>bc</p>", "true true", "<ul><li><b>a</b>bc</li></ul>", "<p><b>a</b>bc</p>", "true false"
        ]
    );
}

/// `textInput`, by which the text editors of many sites go; a word written in pieces goes as one; Enter and access keys press buttons.
#[test]
fn keys_as_scripts_see_them() {
    let mut p = open("<textarea id=t></textarea><div id=h contenteditable>un <i>cu</i><b>vant</b></div><input id=b type=button accesskey=g value=x><script>let no = false;\
        for (const s of [t, h]) { s.addEventListener('textInput', (e) => { console.log(e instanceof TextEvent, JSON.stringify(e.data)); if (no) e.preventDefault(); }); s.addEventListener('input', (e) => console.log(e.inputType, s.value ?? s.innerHTML)); }\
        b.onclick = (e) => console.log('click', document.activeElement.id, e.offsetX); t.focus();</script>");
    for k in ["a", "Enter"] {
        p.key(true, k, "");
        p.key(false, k, "");
    }
    p.run_script("no = true", "t").unwrap();
    p.key(true, "z", "");
    p.run_script("no = false; h.focus(); getSelection().setPosition(h.lastChild.firstChild, 4)", "t").unwrap();
    for (down, k) in [(true, "Control"), (true, "Backspace"), (false, "Backspace"), (false, "Control"), (true, "Alt"), (true, "g"), (false, "g"), (false, "Alt"), (true, "Enter"), (false, "Enter")] {
        p.key(down, k, "");
    }
    p.run_script("try { new TextEvent('x'); } catch (e) { console.log(e.name); } console.log(new KeyboardEvent('keydown', { modifierCapsLock: true }).getModifierState('CapsLock'), b.accessKeyLabel)", "t").unwrap();
    assert_eq!(
        lines(&mut p),
        ["true \"a\"", "insertText a", "true \"\\n\"", "insertLineBreak a\n", "true \"z\"", "deleteWordBackward un&nbsp;", "click b 0", "click b 0", "TypeError", "true Alt+G"]
    );
}

/// Copy, cut and paste by key, with the events; what a page may read of the clipboard by itself.
#[test]
fn the_clipboard() {
    let mut p = open("<input id=a value='unu doi'><input id=b><div id=h contenteditable><b>gros</b></div><script>a.focus(); a.setSelectionRange(0, 3);\
        for (const k of ['copy', 'cut', 'paste']) document.addEventListener(k, (e) => console.log(k, e.target.id, e.clipboardData.types.join()));\
        b.addEventListener('input', (e) => console.log(b.value, e.inputType, e.data)); h.addEventListener('input', () => console.log(h.innerHTML));</script>");
    let ctrl = |p: &mut Page<Arbore>, k: &str| {
        p.key(true, "Control", "");
        p.key(true, k, "");
        p.key(false, k, "");
        p.key(false, "Control", "");
    };
    ctrl(&mut p, "x");
    p.run_script("console.log(a.value); b.focus()", "t").unwrap();
    ctrl(&mut p, "v");
    p.run_script("h.focus(); getSelection().selectAllChildren(h)", "t").unwrap();
    ctrl(&mut p, "c");
    p.run_script("getSelection().collapseToEnd()", "t").unwrap();
    ctrl(&mut p, "v");
    p.run_script("onpaste = (e) => e.preventDefault(); oncopy = (e) => { e.clipboardData.setData('text/plain', 'al meu'); e.preventDefault(); }", "t").unwrap();
    ctrl(&mut p, "c");
    p.run_script("b.value = ''; b.focus(); document.addEventListener('paste', (e) => console.log(e.clipboardData.getData('text')))", "t").unwrap();
    ctrl(&mut p, "v");
    assert_eq!(
        lines(&mut p),
        ["cut a ", " doi", "paste b text/plain", "unu insertFromPaste unu", "copy h ", "paste h text/plain,text/html", "<b>gros</b><b>gros</b>", "copy h ", "paste b text/plain", "al meu"]
    );
}

/// A thing dragged with the mouse from one place to another, with the data that goes along; Escape stops it.
#[test]
fn dragging() {
    let mut p = open("<div id=a draggable=true>A</div><div id=b>B</div><script>for (const t of ['dragstart', 'dragenter', 'dragover', 'dragleave', 'drop', 'dragend', 'pointercancel', 'mouseup']) document.addEventListener(t, (e) => { console.log(t, e.target.id, e.dataTransfer?.dropEffect ?? '');\
        if (t === 'dragstart') { e.dataTransfer.setData('text/plain', 'ceva'); e.dataTransfer.effectAllowed = 'move'; } if (t === 'dragover' && e.target === b) e.preventDefault(); if (t === 'drop') { e.preventDefault(); console.log(e.dataTransfer.getData('text/plain')); } else if (t === 'dragover') console.log(e.dataTransfer.getData('text/plain') === ''); });</script>");
    let (a, b) = (by_id(&p, "a"), by_id(&p, "b"));
    p.mouse("move", Some(a), 5.0, 5.0, 0);
    p.mouse("down", Some(a), 5.0, 5.0, 0);
    p.mouse("move", Some(b), 5.0, 50.0, 0);
    p.mouse("up", Some(b), 5.0, 50.0, 0);
    assert_eq!(
        lines(&mut p),
        ["dragstart a none", "pointercancel b ", "dragenter b move", "dragover b move", "true", "dragover b move", "true", "drop b move", "ceva", "dragend a move"]
    );
    p.mouse("down", Some(a), 5.0, 5.0, 0);
    p.mouse("move", Some(b), 5.0, 50.0, 0);
    p.key(true, "Escape", "");
    assert_eq!(lines(&mut p), ["dragstart a none", "pointercancel b ", "dragenter b move", "dragover b move", "true", "dragleave b none", "dragend a none"]);
}

/// Several frames go by.
fn later(p: &mut Page<Arbore>) {
    for _ in 0..4 {
        pass(50);
        while p.run_timer() {}
    }
}

/// The whole screen and the caught mouse only after the user did something; a captured pointer keeps its events; `autofocus`; who loses the focus.
#[test]
fn screen_mouse_and_focus() {
    let mut p = open("<button id=a>x</button><div id=b>y</div><input id=i autofocus><script>document.onfullscreenchange = () => console.log('ecran', document.fullscreenElement?.id); document.onpointerlockchange = () => console.log('mouse', document.pointerLockElement?.id);\
        b.requestFullscreen().catch((e) => console.log(e.name)); b.onpointerdown = (e) => { b.setPointerCapture(e.pointerId); }; b.onpointermove = (e) => console.log('mișcare', e.target.id); b.onlostpointercapture = () => console.log('lăsat');\
        a.onclick = () => { b.requestFullscreen(); }; navigator.permissions.query({ name: 'geolocation' }).then((s) => console.log(s.state));</script>");
    let (a, b) = (by_id(&p, "a"), by_id(&p, "b"));
    later(&mut p);
    let first = lines(&mut p);
    assert!(first.contains(&"TypeError".to_string()) || first.contains(&"NotAllowedError".to_string()), "{first:?}");
    p.run_script("console.log(document.activeElement.id, i.matches(':focus-visible'))", "t").unwrap();
    p.mouse("down", Some(b), 5.0, 5.0, 0);
    p.mouse("move", Some(a), 50.0, 5.0, 0);
    p.mouse("up", Some(a), 50.0, 5.0, 0);
    p.mouse("move", Some(a), 51.0, 5.0, 0);
    p.mouse("down", Some(a), 51.0, 5.0, 0);
    p.mouse("up", Some(a), 51.0, 5.0, 0);
    later(&mut p);
    p.run_script("console.log(a.matches(':focus'), a.matches(':focus-visible'), document.fullscreenElement?.id)", "t").unwrap();
    p.leave_fullscreen();
    later(&mut p);
    p.run_script("console.log(document.fullscreenElement); a.disabled = true", "t").unwrap();
    later(&mut p);
    p.run_script("console.log(document.activeElement.localName)", "t").unwrap();
    assert_eq!(lines(&mut p), ["i true", "mișcare b", "lăsat", "ecran b", "true false b", "ecran undefined", "null", "body"]);
}

/// `crypto.subtle`: what is sealed opens again, only with the right key; keys go out and come back; they are copied with other values.
#[test]
fn keys_and_signatures() {
    let mut p = open("<script>(async () => { const s = crypto.subtle, t = (x) => new TextEncoder().encode(x), back = (b) => new TextDecoder().decode(b);\
        const k = await s.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']), iv = new Uint8Array(12), c = await s.encrypt({ name: 'AES-GCM', iv }, k, t('salut, lume'));\
        console.log(c.byteLength, back(await s.decrypt({ name: 'AES-GCM', iv }, structuredClone(k), c)));\
        new Uint8Array(c)[0] ^= 1; await s.decrypt({ name: 'AES-GCM', iv }, k, c).catch((e) => console.log(e.name)); await s.exportKey('raw', k).catch((e) => console.log(e.name));\
        const h = await s.importKey('raw', t('cheie'), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign', 'verify']), m = await s.sign('HMAC', h, t('abc'));\
        console.log(new Uint8Array(m).toHex().slice(0, 16), await s.verify('HMAC', h, m, t('abc')), await s.verify('HMAC', h, m, t('abd')));\
        for (const n of ['P-256', 'P-521']) { const e = await s.generateKey({ name: 'ECDSA', namedCurve: n }, true, ['sign', 'verify']), a = { name: 'ECDSA', hash: 'SHA-256' }, j = await s.exportKey('jwk', e.publicKey), q = await s.importKey('jwk', j, { name: 'ECDSA', namedCurve: n }, true, ['verify']);\
          console.log(j.kty, j.crv, await s.verify(a, q, await s.sign(a, e.privateKey, t('x')), t('x'))); }\
        const p = await s.importKey('raw', t('parola'), 'PBKDF2', false, ['deriveBits']); console.log(new Uint8Array(await s.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt: t('sare'), iterations: 10 }, p, 128)).toHex());\
        console.log(new Uint8Array(await s.digest('SHA-1', t('abc'))).toHex()); await s.importKey('pkcs8', t('0'), 'Ed25519', true, ['sign']).catch((e) => console.log(e.name)); })()</script>");
    later(&mut p);
    assert_eq!(lines(&mut p), ["27 salut, lume", "OperationError", "InvalidAccessError", "759beff0a135dabf true false", "EC P-256 true", "EC P-521 true", "0bf79272c2841d2f22f99aa18aed572f", "a9993e364706816aba3e25717850c26c9cd0d89d", "DataError"]);
}

/// Trusted Types: a page that asks for them takes HTML, programs and addresses of programs only from its own functions.
#[test]
fn only_trusted_texts() {
    let mut p = open("<meta http-equiv=Content-Security-Policy content=\"require-trusted-types-for 'script'; trusted-types curat default\"><div id=a></div><script>\
        document.addEventListener('securitypolicyviolation', (e) => console.log(e.violatedDirective, e.sample));\
        const t = (n, f) => { try { console.log(n, f()); } catch (e) { console.log(n, e.name); } }, p = trustedTypes.createPolicy('curat', { createHTML: (s) => s.replace('<i>', '<b>'), createScript: (s) => s });\
        t('text', () => { a.innerHTML = '<i>x'; }); t('bun', () => { a.innerHTML = p.createHTML('<i>x'); return a.innerHTML; }); t('onclick', () => a.setAttribute('onclick', 'x')); t('src', () => { document.createElement('script').src = 'x.js'; });\
        t('eval', () => eval('1 + 1')); t('eval bun', () => eval(p.createScript('1 + 1'))); t('alt nume', () => trustedTypes.createPolicy('altul', {}));\
        trustedTypes.createPolicy('default', { createHTML: (s, type, sink) => `[${type} ${sink}]` }); t('implicit', () => { a.innerHTML = 'x'; return a.textContent; });</script>");
    later(&mut p);
    let l = lines(&mut p);
    let own: Vec<&str> = l.iter().map(String::as_str).filter(|x| !x.starts_with("require") && !x.starts_with("trusted-types") && !x.starts_with("CSP")).collect();
    assert_eq!(own, ["text TypeError", "bun <b>x</b>", "onclick TypeError", "src TypeError", "eval EvalError", "eval bun 2", "alt nume TypeError", "implicit [TrustedHTML Element innerHTML]"]);
    assert!(l.contains(&"require-trusted-types-for Element innerHTML|<i>x".to_string()), "{l:?}");
}

/// `navigation`: a script takes over a navigation; its entries, Back, what is given up.
#[test]
fn a_page_that_navigates_by_itself() {
    let mut p = open("<script>onload = () => setTimeout(async () => { const log = (...a) => console.log(...a), n = navigation;\
        n.onnavigate = (e) => { if (!e.canIntercept || e.info === 'nu') return e.preventDefault(); e.intercept({ handler: async () => { log(e.navigationType, new URL(e.destination.url).pathname, location.pathname); if (e.info === 'rău') throw new Error('rău'); } }); };\
        n.onnavigatesuccess = () => log('gata'); n.onnavigateerror = (e) => log('eroare', e.message);\
        const k = n.currentEntry.key; await n.navigate('/a', { state: { x: 1 } }).finished; log(n.entries().length, n.currentEntry.index, n.currentEntry.getState().x, history.length);\
        await n.navigate('/b', { info: 'nu' }).committed.catch((e) => log(e.name)); log(location.pathname);\
        history.pushState(null, '', '/c'); await 0; await 0; log(n.currentEntry.url, n.canGoBack); await n.navigate('/d', { info: 'rău' }).finished.catch((e) => log(e.message));\
        await n.traverseTo(k).finished; log(location.pathname, n.canGoForward, n.currentEntry.key === k); n.traverseTo('x').committed.catch((e) => log(e.name)); }, 0)</script>");
    later(&mut p);
    later(&mut p);
    assert_eq!(lines(&mut p), ["push /a /a", "gata", "2 1 1 2", "eroare AbortError: The navigation was given up", "AbortError", "/a", "push /c /c", "gata", "https://exemplu.ro/c true", "push /d /d", "eroare Error: rău", "rău", "traverse /pagina.html /pagina.html", "gata", "/pagina.html true true", "InvalidStateError"]);
}

/// Cookies by name, tasks by priority, compressed streams, Escape for what the page has drawn, the place of the user, coloured text.
#[test]
fn small_things_sites_look_for() {
    let mut p = open("<p id=a>unu doi</p><script>const log = (...a) => console.log(...a); (async () => {\
        cookieStore.onchange = (e) => log('schimbat', e.changed.map((c) => `${c.name}=${c.value}`) + '', e.deleted.map((c) => c.name) + '');\
        await cookieStore.set('x', '1'); log((await cookieStore.get('x'))?.value, document.cookie, await cookieStore.get('nu')); await cookieStore.set({ name: 'y', value: 'a;b' }).catch((e) => log(e.name));\
        const order = []; await Promise.all([['c', 'background'], ['b', 'user-visible'], ['a', 'user-blocking']].map(([n, priority]) => scheduler.postTask(() => order.push(n), { priority }))); log(order + '');\
        const t = 'ăîșț '.repeat(999); for (const f of ['gzip', 'deflate', 'deflate-raw']) { const z = await new Response(new Blob([t]).stream().pipeThrough(new CompressionStream(f))).blob(); log(z.size < 200, await new Response(z.stream().pipeThrough(new DecompressionStream(f))).text() === t); }\
        await new Response(new Blob(['nu e gzip']).stream().pipeThrough(new DecompressionStream('gzip'))).text().catch((e) => log(e.name));\
        const w = new CloseWatcher(); w.onclose = () => log('închis');\
        navigator.geolocation.getCurrentPosition(() => log('?'), (e) => log('loc', e.code), { timeout: 20 });\
        const r = new Range(); r.setStart(a.firstChild, 0); r.setEnd(a.firstChild, 3); CSS.highlights.set('cuvânt', new Highlight(r)); log(CSS.highlights.size, [...CSS.highlights.get('cuvânt')][0] + ''); })()</script>");
    for _ in 0..3 {
        later(&mut p);
    }
    p.key(true, "Escape", "Escape");
    later(&mut p);
    let mut l = lines(&mut p);
    l.retain(|x| !x.starts_with("schimbat"));
    assert_eq!(l, ["1 x=1 null", "TypeError", "a,b,c", "true true", "true true", "true true", "TypeError", "1 unu", "loc 3", "închis"]);
}

/// HTML cleaned while it is read, put anywhere, or coming in pieces.
#[test]
fn html_that_is_cleaned() {
    let mut p = open("<div id=a></div><script>const log = (...x) => console.log(...x); (async () => {\
        a.setHTML('<p onclick=\"x()\" class=k>Bună <b>ziua</b><script>alert(1)<\\/script><a href=\"java\\nscript:x\">aici</a><iframe src=x></iframe><!--c--></p>'); log(a.innerHTML);\
        a.setHTML('<i>x</i><b>y</b>', { sanitizer: { replaceWithChildrenElements: ['i'], removeElements: ['b'] } }); log(a.innerHTML);\
        a.appendHTML('<u>z</u>'); a.firstChild.beforeHTML('<s>0</s>'); a.lastChild.replaceWithHTMLUnsafe('<q>1</q>'); log(a.innerHTML);\
        const s = new Sanitizer(); log(s.allowElement('p'), s.removeElement('p'), s.get().elements.some((e) => e.name === 'p'), s.removeUnsafe());\
        try { new Sanitizer({ elements: ['p'], removeElements: ['b'] }); } catch (e) { log(e.name); }\
        log(Document.parseHTML('<title>T</title><body onload=x><p>doc</p><img src=x>').body.innerHTML);\
        window.ran = 0; a.setHTMLUnsafe('<script>ran++<\\/script>'); log(ran); a.setHTMLUnsafe('<script>ran++<\\/script>', { runScripts: true }); log(ran);\
        const w = a.streamHTML().getWriter(); await w.write('<ul><li>unu &am'); log(a.innerHTML); await w.write('p; doi<li onclick=1>tr'); await w.write('ei'); await w.close(); log(a.innerHTML);\
        const u = a.streamAppendHTMLUnsafe({ runScripts: true }).getWriter(); await u.write('<script>ran = document.currentScript.parent'); log(ran); await u.write('Node.id<\\/script><em>gata'); await u.close(); log(ran, a.lastChild.outerHTML); })()</script>");
    later(&mut p);
    assert_eq!(lines(&mut p), [
        "<p>Bună <b>ziua</b><a>aici</a></p>", "x", "<s>0</s>x<q>1</q>", "true true false false", "TypeError", "<p>doc</p>", "0", "1", "<ul><li>unu </li></ul>",
        "<ul><li>unu &amp; doi</li><li>trei</li></ul>", "1", "a <em>gata</em>",
    ]);
}

/// Broken HTML of every kind: the parser always ends, with a tree that holds together, the same whole or in pieces.
#[test]
fn html_made_to_hurt() {
    use cyber_pagina::html::{self, Parser};
    use cyber_pagina::tree::{HTML_NS, MATHML_NS, NewNode, NodeKind, ParserStop, SVG_NS};
    const TAGS: &[&str] = &[
        "a", "b", "i", "nobr", "p", "div", "table", "tbody", "tr", "td", "th", "caption", "colgroup", "col", "select", "option", "optgroup", "template", "svg", "math", "foreignObject", "desc", "mi", "annotation-xml", "title",
        "textarea", "script", "style", "form", "input", "button", "li", "ul", "dd", "dl", "h1", "h2", "frameset", "frame", "html", "head", "body", "br", "hr", "ruby", "rt", "marquee", "object", "noscript", "plaintext", "image", "x-y",
    ];
    let mut seed = 7u64;
    let mut dice = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    fn show(p: &Arbore, n: Node, depth: usize, out: &mut String) {
        assert!(depth < 2000);
        let mut c = p.first_child(n);
        while let Some(x) = c {
            assert_eq!(p.parent(x), Some(n));
            out.push_str(match p.kind(x) {
                Some(NodeKind::Element) => p.local_name(x),
                _ => p.data(x),
            });
            out.push('(');
            show(p, x, depth + 1, out);
            out.push(')');
            c = p.next_sibling(x);
        }
    }
    for round in 0..3000 {
        let mut t = String::new();
        for _ in 0..dice(40) + 1 {
            let tag = TAGS[dice(TAGS.len())];
            match dice(9) {
                0..4 => t += &format!("<{tag}{}>", ["", " id=x", " type=hidden", "/", " encoding=text/html"][dice(5)]),
                4..7 => t += &format!("</{tag}>"),
                7 => t += ["x", " ", "&amp;", "&am", "\0", "<", "\n"][dice(7)],
                _ => t += ["<!--c-->", "<!-", "<?pi d?>", "<![CDATA[x]]>", "<!doctype html>", "</", "<!--"][dice(7)],
            }
        }
        let mut trees = Vec::new();
        for pieces in [false, true] {
            let mut p = Arbore::new(true);
            let doc = p.new_document(true);
            let mut parser = if round % 3 == 0 {
                Parser::new("", doc, None)
            } else {
                let ns = [HTML_NS, HTML_NS, SVG_NS, MATHML_NS][round % 4];
                let el = p.new_node(doc, NewNode::Element { ns, prefix: "", local: TAGS[round % TAGS.len()] });
                let root = p.new_node(doc, NewNode::Fragment);
                html::fragment(&p, "", el, root)
            };
            if round % 5 == 0 {
                // (Some elements removed, some replaced by their children.)
                let names = |l: &str| format!("{}\0{}", l.split(' ').count(), l.split(' ').map(|n| format!("{HTML_NS}\0{n}")).collect::<Vec<_>>().join("\0"));
                let rules = format!("c\0-\0{}\0{}\0-\x000\0-\x000", names(["div tr style", "table b", "p html", "template td"][round / 5 % 4]), names(["i table", "div nobr tbody", "template body", "a tr"][round / 5 % 4]));
                parser = parser.cleaned(Some(std::rc::Rc::new(cyber_pagina::curat::Rules::read(rules.split('\0')))));
            }
            if pieces {
                for c in t.chars() {
                    parser.feed(&c.to_string(), false);
                    while let ParserStop::Script(_) = parser.run(&mut p) {}
                }
                parser.feed("", true);
            } else {
                parser.feed(&t, true);
            }
            while let ParserStop::Script(_) = parser.run(&mut p) {}
            let mut out = String::new();
            let top = if round % 3 == 0 { doc } else { doc + 2 };
            show(&p, top, 0, &mut out);
            trees.push(out);
        }
        assert_eq!(trees[0], trees[1], "{t:?}");
    }
}

/// `caches` and a service worker: what it keeps is there at the next visit, also when the network is not.
#[test]
fn a_page_without_the_network() {
    run(|| {
        let visit = |kept, html: &str, net: bool| {
            let mut tree = Arbore::new(true);
            tree.world.url = "https://exemplu.ro/pagina.html".into();
            tree.world.now_ms = Some(now);
            tree.world.all = true;
            tree.world.services = true;
            tree.world.databases = kept;
            tree.open(html);
            let mut p = Page::new(tree, Limits { max_steps: 50_000_000, ..Limits::default() }).expect("the prelude runs");
            p.load();
            let (mut log, mut asked) = (Vec::new(), Vec::new());
            for _ in 0..60 {
                log.extend(lines(&mut p));
                p.page_mut().world.lines.clear();
                let now: Vec<Request> = p.page_mut().world.requests.drain(..).collect();
                for r in now {
                    asked.push(r.url.trim_start_matches("https://exemplu.ro").to_string());
                    let (kind, body) = match r.url.trim_start_matches("https://exemplu.ro") {
                        "/sw.js" => (
                            "text/javascript",
                            "oninstall = (e) => { skipWaiting(); e.waitUntil(caches.open('v1').then((c) => c.addAll(['/date.txt', '/a.js']))); };\
                             onactivate = (e) => e.waitUntil(clients.claim());\
                             onfetch = (e) => { if (e.request.url.endsWith('/facut')) e.respondWith(new Response('din lucrător', { headers: { x: e.request.method } }));\
                               else e.respondWith(caches.match(e.request).then((r) => r ?? fetch(e.request))); };\
                             onmessage = (e) => e.source.postMessage('înapoi: ' + e.data);",
                        ),
                        "/date.txt" => ("text/plain", "datele"),
                        "/a.js" => ("text/javascript", "console.log('a.js')"),
                        _ => ("text/plain", "din rețea"),
                    };
                    let a = Response { status: 200, status_text: "OK".into(), headers: vec![("Content-Type".into(), kind.into())], body: body.into() };
                    p.response(r.id, if net { Ok(a) } else { Err("no network".into()) });
                }
            }
            (log, asked, std::mem::take(&mut p.page_mut().world.databases))
        };
        let first = "<script>const s = navigator.serviceWorker, t = (u) => fetch(u).then((r) => r.text()).then((x) => console.log(u, x), (e) => console.log(u, e.name));\
            s.onmessage = (e) => console.log(e.data); console.log(s.controller);\
            s.oncontrollerchange = async () => { console.log(s.controller.state); await t('/facut'); await t('/date.txt'); await t('/altele'); console.log((await caches.keys()).join(), (await (await caches.open('v1')).keys()).length); s.controller.postMessage('salut'); };\
            s.register('/sw.js').then((r) => console.log(r.scope, r.installing?.state));</script>";
        let (log, asked, kept) = visit(Default::default(), first, true);
        assert_eq!(log, ["null", "https://exemplu.ro/ installing", "activating", "/facut din lucrător", "/date.txt datele", "/altele din rețea", "v1 2", "înapoi: salut"], "{asked:?}");
        assert_eq!(asked, ["/sw.js", "/date.txt", "/a.js", "/altele"]);
        // The next visit, with the cable out.
        let second = "<script src=/a.js></script><script>const t = (u) => fetch(u).then((r) => r.text()).then((x) => console.log(u, x), (e) => console.log(u, e.name));\
            console.log(navigator.serviceWorker.controller.state); t('/date.txt').then(() => t('/facut')).then(() => t('/altele')).then(() => navigator.serviceWorker.ready).then((r) => r.unregister()).then(console.log);</script>";
        let (log, _, kept) = visit(kept, second, false);
        assert_eq!(log, ["a.js", "activated", "/date.txt datele", "/facut din lucrător", "/altele TypeError", "true"]);
        let (log, ..) = visit(kept, "<script>console.log(navigator.serviceWorker.controller); caches.match('/date.txt').then((r) => r.text()).then(console.log);</script>", false);
        assert_eq!(log, ["null", "datele"]);
    });
}

/// The page itself brought by the service worker of its site: the second visit begins without the network.
#[test]
fn a_site_that_starts_without_the_network() {
    run(|| {
        const SW: &str = "const own = { '/vechi': () => Response.redirect('/nou', 302), '/refuz': () => Promise.reject(1), '/strain': () => fetch('https://alt.ro/', { mode: 'no-cors' }), '/retea': null };\
            oninstall = (e) => { skipWaiting(); e.waitUntil(caches.open('v1').then((c) => c.addAll(['/', '/a.js']))); };\
            onactivate = (e) => e.waitUntil(clients.claim());\
            onfetch = (e) => { const p = new URL(e.request.url).pathname, f = own[p]; if (f === null) return; if (f) { e.respondWith(f()); return; }\
              if (p === '/spune') { e.respondWith((async () => new Response(`<p>${e.request.method} ${e.request.mode} ${e.request.destination} ${e.request.isReloadNavigation} ${e.request.referrer} ${await e.request.text()} ${(await clients.matchAll({ includeUncontrolled: true })).length}</p><script>console.log(document.querySelector('p').textContent, document.referrer)</script>`, { headers: { 'Content-Type': 'text/html', 'Content-Security-Policy': \"img-src 'none'\" } }))()); return; }\
              e.respondWith(caches.match(e.request).then((r) => r ?? fetch(e.request))); };\
            onmessage = (e) => e.source.postMessage('înapoi: ' + e.data);";
        const HOME: &str = "<title>Acasă</title><script src=/a.js></script><script>const s = navigator.serviceWorker; s.onmessage = (e) => console.log(e.data);\
            console.log(document.title, location.href, s.controller?.state ?? null, document.characterSet); if (s.controller) s.controller.postMessage('salut'); else s.register('/sw.js').then((r) => console.log(r.scope));\
            onload = () => console.log('load', performance.getEntriesByType('navigation').length);</script>";
        let visit = |kept, n: Navigation, net: bool| {
            let mut tree = Arbore::new(true);
            tree.world.url = n.url.clone();
            tree.world.now_ms = Some(now);
            tree.world.all = true;
            tree.world.services = true;
            tree.world.databases = kept;
            let through = Page::has_service(&mut tree, &n.url);
            let mut p = Page::new(tree, Limits { max_steps: 50_000_000, ..Limits::default() }).expect("the prelude runs");
            let mut said = Opened::Network;
            let mut waits = through && p.open_through(&n, false);
            if !waits {
                p.page_mut().open(HOME);
                p.load();
            }
            let (mut log, mut asked) = (Vec::new(), Vec::new());
            for _ in 0..60 {
                log.extend(lines(&mut p));
                p.page_mut().world.lines.clear();
                if waits {
                    if let Some(o) = p.opened() {
                        waits = false;
                        said = o;
                        if let Opened::Page(r) = &said {
                            p.page_mut().world.headers = r.headers.clone();
                            p.page_mut().open(&String::from_utf8_lossy(&r.body));
                            p.arrived();
                            p.load();
                        }
                    }
                }
                let now: Vec<Request> = p.page_mut().world.requests.drain(..).collect();
                for r in now {
                    asked.push(r.url.trim_start_matches("https://exemplu.ro").to_string());
                    if let Some(h) = r.headers.iter().find(|h| h.0 == "Sec-Fetch-Site" && r.url.ends_with("/proaspat")) {
                        log.push(format!("{} {:?} {:?}", h.1, r.from, r.headers.iter().find(|h| h.0 == "Referer").map(|h| h.1.as_str())));
                    }
                    let (kind, body) = match r.url.trim_start_matches("https://exemplu.ro") {
                        "/sw.js" => ("text/javascript", SW),
                        "/" => ("text/html; charset=utf-8", HOME),
                        "/a.js" => ("text/javascript", "console.log('a.js')"),
                        _ => ("text/plain", "din rețea"),
                    };
                    let a = Response { status: 200, status_text: "OK".into(), headers: vec![("Content-Type".into(), kind.into())], body: body.into() };
                    p.response(r.id, if net { Ok(a) } else { Err("no network".into()) });
                }
            }
            let kind = match said {
                Opened::Page(_) => "page".to_string(),
                Opened::Network => if through { "network" } else { "none" }.to_string(),
                Opened::Redirect(u) => u,
                Opened::Failed(_) => "failed".to_string(),
            };
            (kind, log, asked, std::mem::take(&mut p.page_mut().world.databases))
        };
        let to = |path: &str| Navigation { url: format!("https://exemplu.ro{path}"), method: "GET".into(), by_user: true, ..Navigation::default() };
        let (kind, log, _, kept) = visit(Default::default(), to("/"), true);
        assert_eq!((kind.as_str(), log), ("none", ["a.js", "Acasă https://exemplu.ro/ null UTF-8", "load 1", "https://exemplu.ro/"].map(String::from).to_vec()));
        // The cable is out from the beginning.
        let (kind, log, asked, kept) = visit(kept, to("/#sus"), false);
        assert_eq!((kind.as_str(), log), ("page", ["a.js", "Acasă https://exemplu.ro/#sus activated UTF-8", "load 1", "înapoi: salut"].map(String::from).to_vec()), "{asked:?}");
        assert_eq!(asked, ["/sw.js"], "only a newer script is looked for");
        let (kind, _, _, kept) = visit(kept, to("/vechi"), false);
        assert_eq!(kind, "https://exemplu.ro/nou");
        let (kind, _, _, kept) = visit(kept, to("/refuz"), false);
        assert_eq!(kind, "failed");
        let (kind, _, _, kept) = visit(kept, to("/strain"), true);
        assert_eq!(kind, "failed", "what cannot be read of another site is not shown as a page of this one");
        let (kind, _, _, kept) = visit(kept, to("/retea"), true);
        assert_eq!(kind, "network");
        // Sent on by the worker, the request is still of the page that has the link: its cookies, what is said about it.
        let link = Navigation { from: cyber_pagina::cookies::From::OtherSiteLink, referrer: "https://alt.ro/".into(), ..to("/proaspat") };
        let (kind, log, _, kept) = visit(kept, link, true);
        assert_eq!((kind.as_str(), log[0].as_str()), ("page", "cross-site OtherSiteLink Some(\"https://alt.ro/\")"));
        let form = Navigation { method: "POST".into(), body: Some(b"a=1".to_vec()), content_type: "application/x-www-form-urlencoded".into(), referrer: "https://exemplu.ro/".into(), ..to("/spune") };
        let (kind, log, _, _) = visit(kept, form, false);
        assert_eq!((kind.as_str(), log), ("page", vec!["POST navigate document false https://exemplu.ro/ a=1 0 ".to_string()]));
    });
}

/// What the page, the site or the server say about a file is checked before it is used.
#[test]
fn files_are_checked() {
    run(|| {
        const CSS: &str = "p { color: red }";
        const JS: &str = "console.log('rulează', document.currentScript.id)";
        const SUM: &str = "ngewhhP73WDIbgwseeu52VAAJgKdGUsu1IUQQsAm8m4=";
        const JS_SUM: &str = "o9r8z3HoSD3XQLknVvbU0mwYmTTenjqIsWV+uSWfmqY=";
        // (The key and the signature of WPT `subresource-integrity/signatures`, RFC 9421 B.1.4.)
        const KEY: &str = "JrQLj5P/89iXES9+vFgrIy29clF9CC/oPPsw3c5D0bs=";
        let visit = |html: &str, policy: &str| {
            let mut tree = Arbore::new(true);
            tree.world.url = "https://exemplu.ro/pagina.html".into();
            tree.world.now_ms = Some(now);
            tree.world.all = true;
            if !policy.is_empty() {
                tree.world.headers = vec![("Integrity-Policy".into(), policy.into())];
            }
            tree.open(html);
            let mut p = Page::new(tree, Limits::default()).expect("the prelude runs");
            p.load();
            let mut log = Vec::new();
            let mut asked = String::new();
            for _ in 0..20 {
                log.extend(lines(&mut p).into_iter().filter(|l| !l.starts_with("http") && !l.starts_with("script not") && !l.starts_with("Integrity")));
                let now: Vec<Request> = p.page_mut().world.requests.drain(..).collect();
                for r in now {
                    let mut headers = Vec::new();
                    let body = if r.url.ends_with(".css") { CSS } else if r.url.contains("semnat") { "window.hello = `world`;" } else { JS };
                    headers.push(("Content-Type".to_string(), if r.url.ends_with(".css") { "text/css" } else { "text/javascript" }.to_string()));
                    headers.push(("Access-Control-Allow-Origin".into(), "*".into()));
                    match r.url.rsplit('/').next().unwrap_or("") {
                        "bun.js" => headers.push(("Unencoded-Digest".into(), format!("sha-256=:{JS_SUM}:"))),
                        "schimbat.js" => headers.push(("Unencoded-Digest".into(), format!("sha-256=:{SUM}:"))),
                        n @ ("semnat.js" | "semnat-prost.js") => {
                            headers.push(("Unencoded-Digest".into(), "sha-256=:PZJ+9CdAAIacg7wfUe4t/RkDQJVKM0mCZ2K7qiRhHFc=:".into()));
                            headers.push(("Signature-Input".into(), format!("s=(\"unencoded-digest\";sf); keyid=\"{KEY}\"; tag=\"ed25519-integrity\"")));
                            let mark = if n == "semnat.js" { "c7bMDgqzbSrojbHC0ewzJBqcI7i0b/KgVFZFIOCS49mrSyxJj+Fqq0ioPySY4fvnq79rGpphAZ+9rYBW83vTCw==" } else { "d7bMDgqzbSrojbHC0ewzJBqcI7i0b/KgVFZFIOCS49mrSyxJj+Fqq0ioPySY4fvnq79rGpphAZ+9rYBW83vTCw==" };
                            headers.push(("Signature".into(), format!("s=:{mark}:")));
                        }
                        _ => {}
                    }
                    if let Some(h) = r.headers.iter().find(|h| h.0 == "Accept-Signature") {
                        asked = h.1.clone();
                    }
                    p.response(r.id, Ok(Response { status: 200, status_text: "OK".into(), headers, body: body.into() }));
                }
            }
            (log, asked)
        };
        let tell = "onload=\"console.log(id, 'da')\" onerror=\"console.log(id, 'nu')\"";
        let sheet = |id: &str, href: &str, sum: &str, more: &str| format!("<link rel=stylesheet id={id} href=\"{href}\" integrity=\"{sum}\" {more} {tell}>");
        let html = sheet("a", "/x.css", &format!("sha256-{SUM}"), "") + &sheet("b", "/x.css", &format!("sha256-{JS_SUM}"), "") + &sheet("c", "/x.css", "sha256-...", "")
            + &sheet("d", "https://alt.ro/x.css", &format!("sha256-{SUM}"), "") + &sheet("e", "https://alt.ro/x.css", &format!("sha256-{SUM}"), "crossorigin");
        let mut log = visit(&html, "").0;
        log.sort();
        assert_eq!(log, ["a da", "b nu", "c da", "d nu", "e da"], "a style sheet is checked as a script is; one of another site only if it can be read");
        let script = |id: &str, src: &str, sum: &str, more: &str| format!("<script id={id} src=\"{src}\" integrity=\"{sum}\" {more} {tell}></script>");
        let (log, _) = visit(&(script("a", "/bun.js", "", "") + &script("b", "/schimbat.js", "", "") + &script("c", "/semnat-prost.js", "", "")), "");
        assert_eq!(log, ["rulează a", "a da", "b nu", "c nu"], "a file that is not the one its server announced");
        let other = "xDnP380zcL4rJ76rXYjeHlfMyPZEOqpJYjsjEppbuXE=";
        let (log, asked) = visit(&(script("a", "/semnat.js", &format!("ed25519-{other} ed25519-{KEY}"), "") + &script("b", "/semnat.js?2", &format!("ed25519-{other}"), "") + &script("c", "/x.js", &format!("ed25519-{KEY}"), "")), "");
        assert_eq!(log, ["a da", "b nu", "c nu"]);
        assert_eq!(asked, format!("sig0=(\"unencoded-digest\";sf);keyid=\"{KEY}\";tag=\"ed25519-integrity\""));
        let html = script("a", "/x.js", "", "") + &script("b", "/x.js?2", &format!("sha256-{JS_SUM}"), "") + &script("c", "/x.js?3", &format!("sha256-{JS_SUM}"), "crossorigin") + "<script>console.log('din pagină')</script>";
        let (log, _) = visit(&html, "blocked-destinations=(script)");
        assert_eq!(log, ["a nu", "b nu", "rulează c", "c da", "din pagină"], "a site that wants all its scripts checked");
    });
}

/// When something is seen, how long an answer takes; what the keyboard does is the user's work.
#[test]
fn what_the_user_waits_for() {
    run(|| {
        let html = "<body style='margin: 0'><div id=gol></div><button id=b style='display: block; width: 100px; height: 30px'>Apasă</button><script>\
            const tell = (l) => l.getEntries().forEach((e) => console.log(e.entryType, e.name, e.duration, e.interactionId > 0, e.target?.id));\
            new PerformanceObserver(tell).observe({ type: 'event', durationThreshold: 16 });\
            new PerformanceObserver(tell).observe({ type: 'first-input', buffered: true });\
            new PerformanceObserver((l) => l.getEntries().forEach((e) => console.log(e.entryType, e.element.id, e.url))).observe({ type: 'largest-contentful-paint', buffered: true });\
            b.onclick = (e) => console.log('click', e.isTrusted); console.log(performance.eventCounts.get('click'), performance.interactionCount);</script>";
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(html);
        let mut p = Page::new(tree, Limits::default()).expect("the prelude runs");
        p.load();
        let first = lines(&mut p);
        assert_eq!(first[0], "0 0");
        p.painted(true);
        let l = lines(&mut p);
        assert!(l.contains(&"largest-contentful-paint b ".to_string()), "{l:?}");
        let b = by_id(&p, "b");
        p.mouse("down", Some(b), 5.0, 5.0, 0);
        p.mouse("up", Some(b), 5.0, 5.0, 0);
        p.page_mut().world.lines.clear();
        // (The frame that shows the answer comes late.)
        pass(200);
        let l = lines(&mut p);
        assert!(l.iter().any(|x| x.starts_with("event pointerdown 2") && x.ends_with("true b")), "{l:?}");
        assert!(l.iter().any(|x| x.starts_with("event click 2") && x.ends_with("true b")), "{l:?}");
        assert!(l.iter().any(|x| x.starts_with("event mousedown 2") && x.ends_with("false b")), "{l:?}");
        assert_eq!(l.iter().filter(|x| x.starts_with("first-input pointerdown")).count(), 1, "{l:?}");
        p.run_script("b.focus(); b.click()", "").unwrap();
        p.key(true, "Enter", "Enter");
        p.run_script("console.log(performance.eventCounts.get('click'), performance.interactionCount)", "").unwrap();
        let l = lines(&mut p);
        assert_eq!(l[..3], ["click false", "click true", "2 2"], "a click made by a script is not one of the user");
        // After he has pressed something, what is drawn is no longer what he waited for.
        p.run_script("gol.innerHTML = '<p>Un text mult mai lung decât ce era pe buton, pe un rând întreg</p>'", "").unwrap();
        p.painted(true);
        let l = lines(&mut p);
        assert!(!l.iter().any(|x| x.starts_with("largest")), "{l:?}");
    });
}

/// The focus goes through frames and windows: who hears of it, where Tab goes, what is inert.
#[test]
fn the_focus_and_frames() {
    run(|| {
        let mut p = open("<input id=a><iframe id=f srcdoc=\"<button id=x>x</button><input id=y><script>onfocus = () => parent.log('cadru+'); onblur = () => parent.log('cadru-')</script>\"></iframe><input id=b><div inert><input id=c><iframe id=g srcdoc='<input>'></iframe></div><input id=d>\
            <script>const l = []; function log(x) { l.push(x) } onfocus = () => log('pagina+'); onblur = () => log('pagina-'); for (const i of [a, b]) { i.onfocus = () => log(i.id + '+'); i.onblur = () => log(i.id + '-') }\
            const now = () => [document.activeElement.id, f.contentDocument.activeElement.id, document.hasFocus(), f.contentDocument.hasFocus()].join(); const tell = () => { console.log(l.splice(0).join(' '), '|', now()) }</script>");
        assert!(lines(&mut p).is_empty());
        let key = |p: &mut Page<Arbore>, shift: bool| {
            if shift {
                p.key(true, "Shift", "ShiftLeft");
            }
            p.key(true, "Tab", "Tab");
            p.key(false, "Tab", "Tab");
            if shift {
                p.key(false, "Shift", "ShiftLeft");
            }
            p.run_script("tell()", "").unwrap();
            lines(p).join("")
        };
        p.run_script("a.focus(); tell()", "").unwrap();
        assert_eq!(lines(&mut p), ["a+ | a,,true,false"]);
        assert_eq!(key(&mut p, false), "a- pagina- cadru+ | f,x,true,true");
        assert_eq!(key(&mut p, false), " | f,y,true,true");
        assert_eq!(key(&mut p, false), "cadru- pagina+ b+ | b,,true,false", "out of the frame, after it");
        assert_eq!(key(&mut p, true), "b- pagina- cadru+ | f,y,true,true");
        assert_eq!(key(&mut p, false), "cadru- pagina+ b+ | b,,true,false");
        assert_eq!(key(&mut p, false), "b- | d,,true,false", "what is inert is passed by");
        p.run_script("c.focus(); console.log(document.activeElement.id); f.contentWindow.focus(); tell(); f.blur(); tell(); console.log(find('nimic'))", "").unwrap();
        assert_eq!(lines(&mut p), ["d", "pagina- cadru+ | f,,true,true", "cadru- pagina+ | ,,true,false", "false"]);
        // What the keys write goes to the frame.
        p.run_script("f.contentDocument.getElementById('y').focus()", "").unwrap();
        p.key(true, "ă", "");
        p.run_script("console.log(f.contentDocument.getElementById('y').value); f.remove(); console.log(document.activeElement === document.body, document.hasFocus())", "").unwrap();
        assert!(lines(&mut p).ends_with(&["ă".to_string(), "true true".to_string()]));
    });
}

/// The user leaves his account: the site wants nothing to be left of it here. And a page that nobody sees waits.
#[test]
fn a_site_that_is_forgotten() {
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/cont".into();
        tree.world.now_ms = Some(now);
        tree.world.all = true;
        tree.world.databases.insert(("https://alt.ro".into(), "m/x".into()), b"{}".to_vec());
        tree.open("<script>localStorage.a = 1; sessionStorage.b = 2; caches.open('v').then((c) => c.put('/x', new Response('x'))).then(() => { const r = indexedDB.open('baza'); r.onupgradeneeded = () => r.result.createObjectStore('s'); r.onsuccess = () => console.log('gata'); });\
            const out = () => fetch('/iesire', { method: 'POST' }).then(async () => { console.log(localStorage.length, sessionStorage.length, (await caches.keys()).length, (await indexedDB.databases()).length); localStorage.a = 3; console.log(localStorage.a); });\
            document.onvisibilitychange = () => console.log(document.visibilityState, document.hidden);</script>");
        let mut p = Page::new(tree, Limits::default()).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["gata"]);
        let mine = |p: &Page<Arbore>| p.page().world.databases.keys().filter(|k| k.0 == "https://exemplu.ro").count();
        assert!(mine(&p) > 0);
        p.run_script("out()", "").unwrap();
        lines(&mut p);
        let id = p.page_mut().world.requests.remove(0).id;
        let headers = vec![("Clear-Site-Data".to_string(), "\"cookies\", \"cache\", \"storage\"".to_string())];
        p.response(id, Ok(Response { status: 200, status_text: "OK".into(), headers, body: Vec::new() }));
        assert_eq!(lines(&mut p), ["0 0 0 0", "3"]);
        assert_eq!((mine(&p), p.page().world.databases.len()), (0, 1), "what another site has kept stays");
        assert_eq!(p.page().world.cleared, [("https://exemplu.ro/iesire".to_string(), true, Some("https://exemplu.ro".to_string()))]);
        p.visible(0, false);
        p.run_script("requestAnimationFrame(() => console.log('cadru')); setTimeout(() => console.log('ceas'), 100)", "").unwrap();
        assert_eq!(lines(&mut p), ["hidden true", "ceas"]);
        p.visible(0, false);
        p.visible(0, true);
        assert_eq!(lines(&mut p), ["visible false", "cadru"]);
    });
}

/// A job that runs between two listeners: what native code (`flatMap`, `map`, `sort`) is working on there must not be taken away
/// by the collector. (It was, until 17 Dec 2026.)
#[test]
fn the_collector_between_listeners() {
    run(|| {
        let mut p = open("<button id=b>b</button><script>\
            const heap = () => { let a; for (let i = 0; i < 300; i++) a = { i, l: [i, { i }] }; return a.i; };\
            const work = () => { const r = Array.from({ length: 600 }, (x, i) => i).flatMap((i) => { heap(); return [i, { i }]; }), m = r.map((x) => { heap(); return typeof x; });\
              console.log(Array.isArray(r), r.length, r[0], r[1]?.i, r[1199]?.i, Array.isArray(m), m.length, m[0], m[1199]); };\
            addEventListener('click', () => { Promise.resolve().then(work); }); addEventListener('click', () => console.log('al doilea'));</script>");
        let b = by_id(&p, "b");
        p.mouse("down", Some(b), 5.0, 5.0, 0);
        p.mouse("up", Some(b), 5.0, 5.0, 0);
        assert_eq!(lines(&mut p), ["true 1200 0 0 599 true 1200 number object", "al doilea"]);
    });
}

/// `Cross-Origin-Opener-Policy`: the page that wants a window of its own gets it, on the way too; a sign-in window of the same
/// policy for popups stays; what is only tried out is told to the site.
#[test]
fn windows_kept_apart() {
    run(|| {
        let told = "<script>const c = new BroadcastChannel('x'); c.postMessage([location.pathname, opener !== null, name, location.origin].join(' '))</script>";
        let go = |own: &[(&str, &str)], script: &str| {
            let html = format!("<script>const c = new BroadcastChannel('x'); c.onmessage = (e) => {{ console.log(e.data); setTimeout(look, 500) }}; {script}</script>");
            open_net(own, &html, |r: &Request| {
                let (coop, body): (&'static str, &'static str) = match r.url.as_str() {
                    "https://exemplu.ro/singur" => ("same-origin", told),
                    "https://exemplu.ro/drum" => return Some((vec![("Cross-Origin-Opener-Policy", "same-origin"), ("Location", "/liber"), ("#status", "302")], "")),
                    "https://exemplu.ro/stricat" => ("same-origin, same-origin", told),
                    "https://exemplu.ro/liber" | "https://alt.ro/liber" => ("unsafe-none", told),
                    "https://exemplu.ro/probat" => return Some((vec![("Cross-Origin-Opener-Policy-Report-Only", "same-origin; report-to=\"r\""), ("Reporting-Endpoints", "r=\"/rapoarte\"")], told)),
                    "https://exemplu.ro/rapoarte" => ("unsafe-none", ""),
                    _ => return None,
                };
                Some((vec![("Cross-Origin-Opener-Policy", coop), ("Content-Type", "text/html")], body))
            })
        };
        let see = "const w = open('URL', 'nume'), look = () => console.log(w.closed, w.length, typeof w.document)";
        let at = |own: &[(&str, &str)], url: &str| go(own, &see.replace("URL", url)).0;
        assert_eq!(at(&[], "/liber"), ["/liber true nume https://exemplu.ro", "false 0 object"]);
        assert_eq!(at(&[], "/stricat"), ["/stricat true nume https://exemplu.ro", "false 0 object"], "a header that cannot be read says nothing");
        assert_eq!(at(&[], "/singur")[0], "/singur false  https://exemplu.ro");
        assert!(at(&[], "/singur")[1].starts_with("true 0"));
        assert_eq!(at(&[], "/drum")[0], "/liber false  https://exemplu.ro", "what was asked for on the way counts");
        assert_eq!(at(&[("Cross-Origin-Opener-Policy", "same-origin")], "/singur")[0], "/singur true nume https://exemplu.ro");
        assert_eq!(at(&[("Cross-Origin-Opener-Policy", "same-origin")], "/liber")[0], "/liber false  https://exemplu.ro");
        assert_eq!(at(&[("Cross-Origin-Opener-Policy", "same-origin-allow-popups")], "/liber")[0], "/liber true nume https://exemplu.ro");
        // A page with a policy of its own, and a window made of a `blob:` address.
        let blob = "const w = open(URL.createObjectURL(new Blob(['<p>x'], { type: 'text/html' })), 'nume'); let k = 0; w.onload = () => console.log(w.document.body.textContent, w.opener === window)";
        assert_eq!(go(&[("Content-Security-Policy", "img-src 'none'"), ("Cross-Origin-Opener-Policy", "same-origin")], blob).0, ["x true"]);
        let (l, asked) = go(&[], &see.replace("URL", "/probat"));
        assert_eq!(l, ["/probat true nume https://exemplu.ro", "false 0 object"], "only tried out: nothing changes");
        assert_eq!(asked.iter().filter(|u| u.ends_with("/rapoarte")).count(), 2, "the navigation, then the use of the window: {asked:?}");
    });
}

/// What was written in a form is there again when the user comes Back to a page that had to be read anew; a password is not.
#[test]
fn fields_come_back_with_the_page() {
    let mut p = open("<iframe id=f src=campuri.html></iframe><script>let k = 0; const all = () => [...f.contentDocument.querySelectorAll('input, textarea, select')]; f.onload = () => { k++;\
        if (k === 1) { const [a, n, b, p, c, s] = all(); a.value = 'unu'; n.value = 'nu'; b.value = 'doi\\nrânduri'; p.value = 'secret'; c.checked = false; s.value = '2'; f.contentWindow.location = 'cadru.html'; }\
        else if (k === 2) setTimeout(() => history.back()); else console.log(JSON.stringify(all().map((x) => x.type === 'checkbox' ? x.checked : x.value))); }</script>");
    assert_eq!(lines(&mut p), ["[\"unu\",\"\",\"doi\\nrânduri\",\"\",false,\"2\"]"]);
    // The same for the page itself, kept by the host.
    let html = "<input id=a><input id=p type=password><input id=c type=checkbox><script>addEventListener('DOMContentLoaded', () => console.log(a.value, p.value, c.checked))</script>";
    let mut p = open(html);
    p.run_script("a.value = 'trei'; p.value = 'secret'; c.checked = true", "t.js").unwrap();
    let kept = p.fields_kept();
    assert!(!kept.contains("secret"));
    let mut tree = Arbore::new(true);
    tree.world.now_ms = Some(now);
    tree.open(html);
    let mut p = Page::new(tree, Limits::default()).expect("the prelude runs");
    p.fields_back(&kept);
    p.load();
    assert_eq!(lines(&mut p), ["trei  true"]);
}

/// `<selectedcontent>`: the button of a list shows what the chosen option holds.
#[test]
fn what_the_button_of_a_list_shows() {
    let mut p = open("<form id=f><select id=s><button><selectedcontent></selectedcontent></button><option value=ro><b>RO</b> lei<script>console.log('o dată')</script></option><option value=eu><b>EU</b> euro</option></select></form>\
        <script>const c = document.querySelector('selectedcontent'), out = [], see = () => out.push(c.innerHTML); see(); s.value = 'eu'; see(); s.options[1].querySelector('b').textContent = 'X'; see(); f.reset(); see();\
        const o = document.createElement('option'); o.selected = true; o.innerHTML = '<i>nou</i>'; s.append(o); see(); o.remove(); see(); queueMicrotask(() => { see(); s.multiple = true; see(); console.log(out.join(' | ')); console.log(s.length, c.constructor.name) });</script>");
    assert_eq!(lines(&mut p), ["o dată", "<b>RO</b> lei | <b>EU</b> euro | <b>EU</b> euro | <b>RO</b> lei | <i>nou</i> | <i>nou</i> | <b>RO</b> lei | <option value=\"ro\"><b>RO</b> lei</option><option value=\"eu\"><b>X</b> euro</option>", "2 HTMLSelectedContentElement"]);
}

/// A list drawn by the page (`appearance: base-select`): the mouse and the keys.
#[test]
fn a_list_drawn_by_the_page() {
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        tree.world.styled = true;
        tree.world.laid = true;
        tree.open(
            "<!doctype html><style>select, ::picker(select) { appearance: base-select }</style><select id=s><option>unu<option id=b>doi<option disabled>trei<option id=d>patru</select><p>\
             <script>const say = (w) => console.log(w, s.matches(':open'), s.value, document.activeElement.value ?? '-'); s.oninput = () => say('input'); s.onchange = () => say('change')</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 50_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        let (s, b) = (by_id(&p, "s"), by_id(&p, "b"));
        let press = |p: &mut Page<Arbore>, n: Node| {
            let at = p.page_mut().rects(n)[0];
            for k in ["move", "down", "up"] {
                p.mouse(k, Some(n), at.x + 2.0, at.y + 2.0, 0);
            }
        };
        let key = |p: &mut Page<Arbore>, k: &str| {
            p.key(true, k, k);
            p.key(false, k, k);
        };
        press(&mut p, s);
        p.run_script("say('deschis')", "t.js").unwrap();
        press(&mut p, b);
        p.run_script("say('ales')", "t.js").unwrap();
        for k in ["ArrowDown", "ArrowDown"] {
            key(&mut p, k);
        }
        p.run_script("say('sageti')", "t.js").unwrap();
        key(&mut p, "Escape");
        p.run_script("say('escape')", "t.js").unwrap();
        for k in ["Enter", "End", "Enter"] {
            key(&mut p, k);
        }
        p.run_script("say('enter')", "t.js").unwrap();
        assert_eq!(
            lines(&mut p),
            ["deschis true unu unu", "input false doi doi", "change false doi doi", "ales false doi doi", "sageti true doi patru", "escape false doi doi", "input false patru patru", "change false patru patru", "enter false patru patru"]
        );
    });
}

/// `IntersectionObserver` with `trackVisibility`: what lies over an element, what makes it paler, how often it looks.
#[test]
fn what_the_user_really_sees() {
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        tree.world.styled = true;
        tree.world.laid = true;
        tree.open(
            "<!doctype html><style>body { margin: 0 } #t, #o { width: 100px; height: 100px }</style><div id=p><div id=t></div></div><div id=o>x</div><script>\
             const l = [], at = []; new IntersectionObserver((e) => { for (const x of e) { l.push(x.isIntersecting, x.isVisible); at.push(x.time) } }, { trackVisibility: true, delay: 150 }).observe(t);\
             const steps = [() => { o.style.marginTop = '-10px' }, () => { o.style.opacity = '0' }, () => { p.style.opacity = '.9' }, () => { p.style.opacity = ''; o.style.cssText = 'margin-top: 20px; box-shadow: 0 -30px 5px red' }, () => { o.style.cssText = 'margin-top: -50px; position: relative; z-index: -1' }, () => { t.style.display = 'none' }];\
             const next = () => { console.log(l.splice(0).join()); const s = steps.shift(); if (!s) { console.log(at.every((x, i) => i === 0 || x - at[i - 1] >= 150)); return; } s(); setTimeout(next, 600) }; setTimeout(next, 600);\
             const i = new IntersectionObserver(() => {}, { trackVisibility: true }); console.log(i.delay, i.trackVisibility, 'isVisible' in IntersectionObserverEntry.prototype);</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 50_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        let l = lines(&mut p);
        assert_eq!(l, ["100 true true", "true,true", "true,false", "true,true", "true,false", "", "true,true", "false,false", "true"], "(a shadow covers too: still not seen)");
    });
}

/// Old sites write a form among the rows of a table: the HTML parser takes the fields out of it, but they stay its own and are sent
/// with it, until the form or the field goes somewhere else.
#[test]
fn a_form_among_the_rows_of_a_table() {
    run(|| {
        let (l, asked) = open_net(
            &[],
            "<table><form id=f action=/cauta target=c><tr><td><input id=q name=q value=aur><td><select name=m><option>RON<option selected>EUR</select><td><input id=x name=x form=alt value=nu><tr><td><button id=b name=b value=da>Caută</button><a id=k href='javascript:void(0)' target=c onclick='f.submit()'>Trimite</a></form></table>\
             <iframe name=c></iframe><input id=z name=z value=nu><script>console.log(f.contains(q), q.form === f, f.length, f.q === q, x.form, z.form, new URLSearchParams(new FormData(f)).toString());\
             b.onclick = () => { f.submit(); q.value = 'argint' }; b.click();\
             const g = document.createElement('div'); g.innerHTML = '<table><form id=h><tr><td><input id=i></table>'; document.body.append(g); const h = g.querySelector('form'); console.log(i.form === h); h.remove(); console.log(i.form, h.length); g.append(h); console.log(i.form);\
             setTimeout(() => { document.body.append(f.parentNode); console.log(q.form === f); document.body.append(q); console.log(q.form, f.length) }, 500); document.querySelector('iframe').onload = (e) => { e.target.onload = null; k.click() }</script>",
            |r| r.url.contains("/cauta").then(|| (vec![("Content-Type", "text/html")], "<p>gata")),
        );
        assert_eq!(l, ["false true 3 true null null q=aur&m=EUR", "true", "null 0", "null", "true", "null 2"]);
        assert_eq!(asked, ["GET /cauta?q=argint&m=EUR&b=da", "GET /cauta?m=EUR"], "what the button sends, once; then the old kind of link that sends a form");
    });
}

/// What another site has allowed is not asked again for a while; `<base target>` counts for links and forms.
#[test]
fn asked_once_and_base_target() {
    run(|| {
        let (l, asked) = open_net(
            &[],
            "<base target=c><iframe name=c></iframe><a id=a href=/unu>1</a><a id=b href=/doi target=_self download>2</a><script>\
             const ask = (u, h) => fetch(u, { method: 'PUT', headers: h }).then((r) => console.log(r.status), (e) => console.log(e.name));\
             (async () => { await ask('https://alt.ro/x', { a: 1 }); await ask('https://alt.ro/x', { a: 2 }); await ask('https://alt.ro/x', { b: 1 }); await ask('https://alt.ro/y', { a: 1 }); await ask('https://alt.ro/y', { a: 1 }); a.click(); b.click() })()</script>",
            |r| {
                let cors = |age| vec![("Access-Control-Allow-Origin", "*"), ("Access-Control-Allow-Methods", "PUT"), ("Access-Control-Allow-Headers", "a"), ("Access-Control-Max-Age", age)];
                Some((if r.url.contains("alt.ro/x") { cors("60") } else if r.url.contains("alt.ro/y") { cors("0") } else { vec![("Content-Type", "text/html")] }, ""))
            },
        );
        assert_eq!(l, ["200", "200", "TypeError", "200", "200"]);
        let x = |m: &str, p: &str| format!("{m} https://alt.ro/{p}");
        assert_eq!(asked, [x("OPTIONS", "x"), x("PUT", "x"), x("PUT", "x"), x("OPTIONS", "x"), x("OPTIONS", "y"), x("PUT", "y"), x("OPTIONS", "y"), x("PUT", "y"), "GET /unu".into()]);
    });
}

/// A page whose tree answers questions about styles.
fn styled(html: &str) -> Page<Arbore> {
    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/pagina.html".into();
    tree.world.now_ms = Some(now);
    tree.world.styled = true;
    tree.open(html);
    let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
    p.load();
    p
}

/// The answers about the style that moves are kept while nothing changes: each change is seen at once, a transition
/// that comes with a class later, and one of a pseudo-element.
#[test]
fn motion_answers_follow_each_change() {
    run(|| {
        let mut p = styled(
            "<style>#a { width: 10px } #a.on { transition: width 1s linear } #a.w { width: 50px } #b::before { content: 'x'; width: 0px; transition: width 1s linear } #b.w::before { width: 20px }</style><div id=a></div><div id=b></div><script>\
             document.addEventListener('transitionrun', (e) => console.log(e.target.id, e.propertyName, e.pseudoElement));\
             addEventListener('load', () => { getComputedStyle(a).width; a.classList.add('w'); console.log(a.getAnimations().length, getComputedStyle(a).width); a.classList.remove('w'); getComputedStyle(a).width;\
             a.classList.add('on'); getComputedStyle(a).width; a.classList.add('w'); console.log(a.getAnimations().length); b.classList.add('w'); console.log(document.getAnimations().length) })</script>",
        );
        assert_eq!(lines(&mut p), ["0 50px", "1", "2", "a width ", "b width ::before"]);
    });
}

/// Transitions and animations of style sheets: they begin when the style changes, turn back from where they are, tell their events
/// and are animations that scripts can hold.
#[test]
fn transitions_and_animations_of_sheets() {
    run(|| {
        let mut p = styled(
            "<style>.m { --t: .2s; opacity: 1; transition: opacity var(--t) linear } .inchis { opacity: 0 } @keyframes merge { to { left: 100px } } #d { left: 0px } #c.x { animation: merge 50ms 2 }\
             #n { @starting-style { width: 0px } width: 100px; transition: width 1s linear }</style><div id=m class=m></div><div id=d style='transition: left 1s linear; left: 0px'></div><div id=c></div><script>\
             const log = (e) => console.log(e.type, e.propertyName ?? e.animationName, e.elapsedTime); for (const t of ['transitionrun', 'transitionend', 'transitioncancel', 'animationstart', 'animationiteration', 'animationend']) document.addEventListener(t, log);\
             document.addEventListener('transitionend', (e) => { if (e.target.id === 'm') { e.target.remove(); console.log('închis', e.target.isConnected) } });\
             addEventListener('load', () => { getComputedStyle(m).opacity; m.classList.add('inchis'); const a = m.getAnimations()[0]; console.log(a instanceof CSSTransition, a.transitionProperty, a.effect.getTiming().duration, getComputedStyle(m).opacity);\
             setTimeout(() => { c.classList.add('x'); console.log(c.getAnimations()[0].animationName) }, 400);\
             setTimeout(() => { d.style.left = '100px'; const t = d.getAnimations()[0]; t.currentTime = 250; d.style.left = '0px'; const u = d.getAnimations()[0]; console.log(t === u, t.playState, getComputedStyle(d).left, u.effect.getTiming().duration); d.style.display = 'none'; console.log(d.getAnimations().length) }, 600);\
             setTimeout(() => { const n = document.createElement('div'); n.id = 'n'; document.body.append(n); console.log(getComputedStyle(n).width) }, 800) })</script>",
        );
        assert_eq!(
            lines(&mut p),
            [
                "true opacity 200 1", "transitionrun opacity 0", "transitionend opacity 0.2", "închis false", "merge", "animationstart merge 0", "animationiteration merge 0.05", "animationend merge 0.1",
                "false idle 25px 250", "0", "0px", "transitionrun width 0", "transitionend width 1"
            ]
        );
        // A page engine that runs them itself only tells what happens.
        let mut p = open("<div id=d></div><script>d.ontransitionend = (e) => console.log(e.propertyName, e.elapsedTime, e.isTrusted, e.bubbles); d.onanimationend = (e) => console.log(e.animationName, e.pseudoElement)</script>");
        let d = by_id(&p, "d");
        p.css_motion(d, "transitionend", "height", 0.3, "");
        p.css_motion(d, "animationend", "a", 1.0, "::before");
        p.css_motion(d, "altceva", "a", 1.0, "");
        assert_eq!(lines(&mut p), ["height 0.3 true true", "a ::before"]);
    });
}

/// `@import`: the sheets come through the page's own requests, the scripts after them wait, and the page engine gets one whole text.
#[test]
fn sheets_that_take_in_others() {
    run(|| {
        let (l, asked) = open_net(
            &[],
            "<link id=a rel=stylesheet href=css/a.css><style id=s>@import 'lipsa.css'; b { color: red }</style><p id=p>x</p><i id=i>y</i><u id=u>z</u>\
             <script>const c = (e) => getComputedStyle(e).color; console.log(c(p), c(i), a.sheet.cssRules[0].styleSheet.cssRules.length, document.styleSheets.length); a.onload = () => console.log('încă o dată');\
             a.media = 'print'; console.log(c(p)); a.media = 'all'; console.log(c(p)); a.rel = 'alt'; console.log(c(p), a.sheet)</script>\
             <script type=module>import { de } from './m/unu.js'; console.log(de, c(u))</script><link rel=stylesheet href=tarziu.css>",
            |r| {
                let css = |t| Some((vec![("Content-Type", "text/css")], t));
                let js = |t| Some((vec![("Content-Type", "text/javascript"), ("Referrer-Policy", "unsafe-url")], t));
                let by = r.headers.iter().find(|h| h.0 == "Referer").map_or("", |h| h.1.as_str());
                match r.url.trim_start_matches("https://exemplu.ro/") {
                    "css/a.css" => css("@charset \"utf-8\"; @import url(b/b.css) screen; @import 'print.css' print; p { margin: 0 }"),
                    "css/b/b.css" => {
                        assert_eq!(by, "https://exemplu.ro/css/a.css");
                        css("@import '../a.css'; p { color: rgb(1, 2, 3) } i { color: rgb(4, 5, 6); background: url(x.png) }")
                    }
                    "css/print.css" => css("i { color: rgb(9, 9, 9) }"),
                    "tarziu.css" => css("u { color: rgb(7, 8, 9) }"),
                    "m/unu.js" => js("export * from './doi.js'"),
                    "m/doi.js" => {
                        assert_eq!(by, "https://exemplu.ro/m/unu.js");
                        js("export const de = 'doi'")
                    }
                    _ => None,
                }
            },
        );
        assert_eq!(l, ["rgb(1, 2, 3) rgb(4, 5, 6) 3 2", "rgb(0, 0, 0)", "rgb(1, 2, 3)", "rgb(0, 0, 0) null", "doi rgb(7, 8, 9)"]);
        assert_eq!(asked.iter().filter(|a| a.ends_with("a.css")).count(), 1, "{asked:?}");
    });
}

/// Tab goes from a button into the popover that it has opened, wherever that is written, and back out next to it; Esc and a press
/// outside close a dialog that allows it; a press around a modal dialog is one on the dialog.
#[test]
fn tab_through_what_is_open() {
    run(|| {
        let mut p = styled(
            "<div id=m popover><button id=u>1</button><button id=v>2</button></div><button id=a>a</button><button id=b popovertarget=m>meniu</button><button id=c>c</button><p id=t>text</p><button id=e>e</button>\
             <dialog id=d closedby=any open><i id=i>x</i></dialog><script>document.addEventListener('focusin', (x) => console.log(x.target.id)); d.oncancel = () => console.log('cancel'); d.onclose = () => console.log('închis');\
             document.addEventListener('click', (x) => console.log('clic', x.target.id));</script>",
        );
        let tab = |p: &mut Page<Arbore>| {
            p.key(true, "Tab", "Tab");
            p.key(false, "Tab", "Tab");
        };
        let (b, t) = (by_id(&p, "b"), by_id(&p, "t"));
        p.mouse("down", Some(b), 1.0, 1.0, 0);
        p.mouse("up", Some(b), 1.0, 1.0, 0);
        for _ in 0..3 {
            tab(&mut p);
        }
        p.mouse("down", Some(t), 1.0, 1.0, 0);
        p.mouse("up", Some(t), 1.0, 1.0, 0);
        tab(&mut p);
        assert_eq!(lines(&mut p), ["b", "cancel", "clic b", "u", "v", "c", "clic t", "e", "închis"]);
    });
}

/// CSS Typed OM: styles as numbers and objects, and what `el.style` refuses since every property has its grammar.
#[test]
fn styles_as_numbers() {
    run(|| {
        let mut p = styled(
            "<style>#a { width: 50%; margin-left: 2em } </style><div id=a style='font-size: 10px'>x</div><script>\
             const m = a.attributeStyleMap, c = a.computedStyleMap(), no = (f) => { try { f(); return 'da'; } catch (e) { return e.name; } };\
             m.set('width', CSS.px(10).add(CSS.percent(5))); console.log(a.style.width, m.get('width').constructor.name, CSS.in(1).to('px').value, m.size);\
             m.delete('width'); console.log(c.get('width') + '', c.get('margin-left') + '', c.get('opacity').value, c.get('display') + '');\
             m.set('transform', new CSSTransformValue([new CSSTranslate(CSS.px(1), CSS.px(2)), new CSSRotate(CSS.turn(0.5))])); console.log(a.style.transform, m.get('transform')[1].angle + '');\
             console.log(no(() => m.set('width', CSS.deg(1))), no(() => CSS.px(1).add(CSS.s(1))), no(() => m.get('nu-e')), CSSNumericValue.parse('calc(1px + 2px * 3)') + '');\
             m.append('transition-duration', CSS.s(1), '200ms'); console.log(a.style.transitionDuration, m.getAll('transition-duration').length, document.styleSheets[0].cssRules[0].styleMap.get('width').unit);\
             a.style.mixBlendMode = 'color'; a.style.alignItems = 'strâmb'; a.style.width = 'calc(1deg)'; a.style.height = 'calc(100% - 10px)'; console.log(a.style.mixBlendMode, `[${a.style.alignItems}]`, `[${a.style.width}]`, a.style.height)</script>",
        );
        assert_eq!(
            lines(&mut p),
            ["calc(5% + 10px) CSSMathSum 96 2", "50% 20px 1 block", "translate(1px, 2px) rotate(0.5turn) 0.5turn", "TypeError TypeError TypeError calc(7px)", "1s, 200ms 2 percent", "color [] [] calc(100% - 10px)"]
        );
    });
}

/// What a worker gets belongs to the worker: buffers, pictures; and a worker made from a text runs in a closed frame too.
#[test]
fn messages_belong_to_who_gets_them() {
    run(|| {
        let mut p = styled(
            "<iframe id=f sandbox=allow-scripts srcdoc=\"<script>const w = new Worker(URL.createObjectURL(new Blob(['postMessage(self.origin)']))); w.onmessage = (e) => parent.postMessage('cadru ' + e.data, '*');</script>\"></iframe><script>\
             onmessage = (e) => console.log(e.data);\
             const w = new Worker(URL.createObjectURL(new Blob(['onmessage = (e) => { const [b, i] = e.data; postMessage([b instanceof ArrayBuffer, i.data instanceof Uint8ClampedArray, i.width].join()); close(); setInterval(() => postMessage(\"nu\"), 1); }'])));\
             w.onmessage = (e) => console.log(e.data); w.onerror = () => console.log('eroare'); w.postMessage([new ArrayBuffer(3), new ImageData(2, 2)]);</script>",
        );
        let mut l = lines(&mut p);
        l.sort();
        assert_eq!(l, ["cadru null", "true,true,2"]);
    });
}

// ---- what the user gives to a page: files, answers, choices, paper

fn click(p: &mut Page<Arbore>, id: &str) {
    let n = by_id(p, id);
    for kind in ["move", "down", "up"] {
        p.mouse(kind, Some(n), 1.0, 1.0, 0);
    }
}
fn file(name: &str, path: &str, kind: &str, text: &str) -> GivenFile {
    GivenFile { name: name.into(), path: path.into(), content_type: kind.into(), modified: 1234.0, bytes: text.into() }
}

#[test]
fn files_chosen_for_a_field() {
    run(|| {
        let mut p = styled(
            "<form id=f><label id=e>Poza<input type=file id=a name=poza accept='image/*,.pdf' multiple></label></form><script>\
             for (const t of ['input', 'change', 'cancel']) a.addEventListener(t, (e) => console.log(t, e.isTrusted, e.bubbles, a.files.length, a.value));\
             a.onchange = async () => { const f = a.files[0]; console.log(f.name, f.type, f.size, f.lastModified, await f.text(), f instanceof File, new FormData(f.form ?? document.forms[0]).getAll('poza').length); };</script>",
        );
        let a = by_id(&p, "a");
        click(&mut p, "e");
        assert_eq!(p.page().world.asked, [format!("{a} Files {{ many: true, folder: false, accept: \"image/*,.pdf\", camera: \"\" }}")]);
        p.chose_files(a, Some(vec![file("apus.png", "", "image/png", "abc"), file("b.pdf", "", "application/pdf", "")]));
        assert_eq!(lines(&mut p), ["input true true 2 C:\\fakepath\\apus.png", "change true true 2 C:\\fakepath\\apus.png", "apus.png image/png 3 1234 abc true 2"]);
        p.chose_files(a, None);
        assert_eq!(lines(&mut p), ["cancel true true 2 C:\\fakepath\\apus.png"]);
    });
}

#[test]
fn files_only_when_asked_for() {
    run(|| {
        // A script alone cannot open the list; a field that takes one file gets one; a closed field gets none; a folder keeps its paths.
        let mut p = styled(
            "<input type=file id=a><input type=file id=b disabled><input type=file id=c webkitdirectory><input type=text id=d><button id=s onclick='a.click(); c.showPicker()'>x</button>\
             <script>a.click(); try { a.showPicker() } catch (e) { console.log(e.name) }\
             onchange = (e) => console.log(e.target.id, [...e.target.files].map((f) => f.webkitRelativePath || f.name).join());</script>",
        );
        assert_eq!(p.page().world.asked.len(), 0);
        for id in ["a", "b", "c", "d"] {
            let n = by_id(&p, id);
            p.chose_files(n, Some(vec![file("1.jpg", "Poze/1.jpg", "image/jpeg", ""), file("2.jpg", "Poze/vara/2.jpg", "image/jpeg", "")]));
        }
        assert_eq!(lines(&mut p), ["NotAllowedError", "a Poze/1.jpg", "c Poze/1.jpg,Poze/vara/2.jpg"]);
        click(&mut p, "s");
        assert_eq!(p.page().world.asked.len(), 1, "one press, one list");
    });
}

#[test]
fn files_given_inside_a_frame() {
    run(|| {
        let mut p = styled("<iframe id=f srcdoc=\"<input type=file id=x><script>x.onchange = () => parent.console.log(x.files[0] instanceof File, x.files instanceof FileList, x.files[0].name)</script>\"></iframe>");
        let l = lines(&mut p);
        assert!(l.is_empty(), "{l:?}");
        let f = by_id(&p, "f");
        let _ = p.run_script("f.contentDocument.getElementById('x').dataset.da = 1", "");
        let n = (1..500).find(|n| cyber_pagina::tree::attr(p.page(), *n, "data-da").is_some()).unwrap();
        assert_ne!(n, f);
        p.chose_files(n, Some(vec![file("a.txt", "", "text/plain", "a")]));
        assert_eq!(lines(&mut p), ["true true a.txt"]);
    });
}

#[test]
fn files_dropped_on_the_page() {
    run(|| {
        let mut p = styled(
            "<div id=z>aici</div><p id=n>nu</p><input type=file id=i><script>\
             z.ondragenter = (e) => console.log('enter', e.dataTransfer.types.join(), e.dataTransfer.items[0].kind, e.dataTransfer.files.length);\
             z.ondragover = (e) => e.preventDefault(); z.ondragleave = () => console.log('leave');\
             z.ondrop = async (e) => { e.preventDefault(); const l = e.dataTransfer.files, w = [...e.dataTransfer.items].map((x) => x.webkitGetAsEntry()); console.log('drop', l.length, l[0].name, w.map((x) => x.name + (x.isDirectory ? '/' : '')).join());\
               w[1].createReader().readEntries((l) => { console.log(l.map((x) => x.fullPath).sort().join()); l.find((x) => x.isFile).file((f) => console.log(f.name, f.size)); }); };\
             i.onchange = () => console.log('camp', i.files.length);</script>",
        );
        let (z, n, i) = (by_id(&p, "z"), by_id(&p, "n"), by_id(&p, "i"));
        let files = || vec![file("a.png", "", "image/png", "abc"), file("1.jpg", "Poze/1.jpg", "image/jpeg", "12"), file("2.jpg", "Poze/vara/2.jpg", "image/jpeg", "")];
        assert!(!p.drag_over(Some(n), 1.0, 1.0, &["image/png"]));
        assert!(p.drag_over(Some(z), 1.0, 1.0, &["image/png"]));
        p.drag_out();
        assert_eq!(lines(&mut p), ["enter Files file 0", "leave"]);
        assert!(p.drag_over(Some(z), 1.0, 1.0, &["image/png", ""]));
        assert!(p.drop_files(Some(z), 1.0, 1.0, files()));
        assert_eq!(lines(&mut p), ["enter Files file 0", "drop 2 a.png a.png,Poze/", "/Poze/1.jpg,/Poze/vara", "1.jpg 2"]);
        assert!(!p.drop_files(Some(n), 1.0, 1.0, files()));
        assert!(p.drop_files(Some(i), 1.0, 1.0, files()));
        assert_eq!(lines(&mut p), ["camp 1"]);
    });
}

#[test]
fn questions_for_the_user() {
    run(|| {
        let mut p = styled(
            "<button id=a onclick=\"alert('Salut\\r\\nlume'); console.log(confirm('Sigur vrei să ștergi?'), confirm('Sigur?'), prompt('Cum te cheamă?', 'Ion'), prompt('Și?'), prompt())\">x</button>",
        );
        // (For `alert`, the two `confirm`s, then the three `prompt`s: nothing is left for the last one.)
        p.page_mut().world.answers.extend(["", "", "", "Ana", ""].map(String::from));
        click(&mut p, "a");
        assert_eq!(lines(&mut p), ["[alert] Salut\nlume", "true true Ana  null"]);
        assert_eq!(p.page().world.asked[1], "Confirm https://exemplu.ro Sigur vrei să ștergi?");
        assert_eq!(p.page().world.asked[3], "Prompt(\"Ion\") https://exemplu.ro Cum te cheamă?");
    });
}

#[test]
fn questions_that_may_not_be_asked() {
    run(|| {
        let mut p = styled(
            "<iframe sandbox='allow-scripts' srcdoc=\"<script>setTimeout(() => { alert('cadru închis'); parent.postMessage('a ' + confirm('x'), '*') }, 5)</script>\"></iframe><iframe srcdoc=\"<script>setTimeout(() => parent.postMessage('b ' + confirm('x'), '*'), 5)</script>\"></iframe>\
             <script>onmessage = (e) => console.log(e.data); onbeforeunload = () => { console.log('pleacă', confirm('Rămâi?')); };</script>",
        );
        p.page_mut().world.answers.extend(["", "", ""].map(String::from));
        let mut l = lines(&mut p);
        l.sort();
        assert_eq!(l, ["a false", "b true"]);
        assert!(p.may_leave());
        assert_eq!(lines(&mut p), ["pleacă false"]);
        assert_eq!(p.page().world.asked, ["Confirm https://exemplu.ro x"]);
    });
}

#[test]
fn a_line_chosen_from_a_list() {
    run(|| {
        let mut p = styled(
            "<select id=s><option id=o1 value=1>unu<option id=o2 value=2>doi<option id=o3 value=3 disabled>trei</select><select id=m multiple><option id=m1>a<option id=m2>b<option id=m3>c</select>\
             <select id=n onmousedown='event.preventDefault()'><option>x</select><script>for (const t of ['input', 'change']) addEventListener(t, (e) => console.log(t, e.target.id, [...e.target.selectedOptions].map((o) => o.id).join()))</script>",
        );
        let [s, m, o2, o3, m1, m3] = ["s", "m", "o2", "o3", "m1", "m3"].map(|x| by_id(&p, x));
        for id in ["s", "n", "m"] {
            click(&mut p, id);
        }
        assert_eq!(p.page().world.asked, [format!("{s} List {{ many: false }}")], "only a closed list, and not when the page says no");
        p.chose_options(s, &[o3]);
        p.chose_options(s, &[o2]);
        p.chose_options(s, &[o2]);
        p.chose_options(m, &[m1, m3]);
        assert_eq!(lines(&mut p), ["input s o2", "change s o2", "input m m1,m3", "change m m1,m3"]);
        // With the keys too.
        p.key(true, " ", "Space");
        let _ = p.run_script("s.focus()", "");
        p.key(true, " ", "Space");
        assert_eq!(p.page().world.asked.len(), 2);
    });
}

#[test]
fn a_day_and_a_colour() {
    run(|| {
        let mut p = styled(
            "<input type=date id=d><input type=color id=c value='#000000'><input type=date id=r readonly><input type=time id=t><script>for (const t of ['input', 'change']) addEventListener(t, (e) => console.log(t, e.target.id, e.target.value))</script>",
        );
        let [d, c, r, t] = ["d", "c", "r", "t"].map(|x| by_id(&p, x));
        for id in ["d", "c", "r", "t"] {
            click(&mut p, id);
        }
        assert_eq!(p.page().world.asked, [format!("{d} Moment(\"date\")"), format!("{c} Color"), format!("{t} Moment(\"time\")")]);
        p.chose_value(d, "2026-12-18", true);
        p.chose_value(d, "2026-12-18", true);
        p.chose_value(d, "nu e o zi", true);
        p.chose_value(r, "2026-12-18", true);
        p.chose_value(c, "#ff0000", false);
        p.chose_value(c, "#00FF00", false);
        p.chose_value(c, "#00ff00", true);
        assert_eq!(lines(&mut p), ["input d 2026-12-18", "change d 2026-12-18", "input d ", "change d ", "input c #ff0000", "input c #00ff00", "change c #00ff00"]);
    });
}

#[test]
fn a_page_on_paper() {
    run(|| {
        let mut p = styled(
            "<button id=a onclick='print()'>x</button><iframe id=f srcdoc='<script>onbeforeprint = () => parent.console.log(\"cadru înainte\"); onafterprint = () => parent.console.log(\"cadru după\")</script>'></iframe><script>const q = matchMedia('print'), e = matchMedia('screen');\
             q.onchange = () => console.log('q', q.matches, e.matches); onbeforeprint = () => console.log('înainte', q.matches); onafterprint = () => console.log('după', q.matches); print();</script>",
        );
        let whole = ["înainte false", "cadru înainte", "q true false", "[print]", "q false true", "după false", "cadru după"];
        // (Asked for while the page was still coming: when it is whole.)
        assert_eq!(lines(&mut p), whole);
        click(&mut p, "a");
        assert_eq!(lines(&mut p), whole);
        p.on_paper(true);
        p.on_paper(false);
        assert_eq!(lines(&mut p).len(), 6);
    });
}

/// Every list of the page can be walked with `for … of`, as scripts do without thinking.
#[test]
fn lists_can_be_walked() {
    run(|| {
        let mut p = styled(
            "<style>a{b:c}</style><script>const bad = []; for (const k of Object.getOwnPropertyNames(window)) { const C = window[k]; if (typeof C !== 'function' || !C.prototype || k === 'Function' || k === 'String' || k === 'Array') continue;\
             const d = Object.getOwnPropertyDescriptor(C.prototype, 'length'); if (d && d.get && !(Symbol.iterator in C.prototype)) bad.push(k); } console.log(bad.sort().join());</script>",
        );
        assert_eq!(lines(&mut p), ["AudioBuffer,CSSPerspective,CharacterData,History,OfflineAudioContext,Storage,TimeRanges"]);
    });
}

// ---- the mouse and the keys of every day. (Here a letter is half as wide as it is high: 8 of 16.)

fn laid(html: &str) -> Page<Arbore> {
    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/pagina.html".into();
    tree.world.now_ms = Some(now);
    tree.world.styled = true;
    tree.world.laid = true;
    tree.open(html);
    let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
    p.load();
    p
}
fn press(p: &mut Page<Arbore>, keys: &[&str]) {
    for k in keys {
        match k.strip_prefix('+') {
            Some(m) if !m.is_empty() => p.key(true, m, m),
            _ => match k.strip_prefix('-') {
                Some(m) if !m.is_empty() => p.key(false, m, m),
                _ => {
                    p.key(true, k, "");
                    p.key(false, k, "")
                }
            },
        };
    }
}
const FIELD: &str = "<style>body{margin:0} input,textarea{display:block;margin:0;border:0;padding:0;font:16px x;line-height:20px;width:400px;height:20px} textarea{height:80px}</style>";
fn said(p: &mut Page<Arbore>, id: &str) -> String {
    let _ = p.run_script(&format!("console.log({id}.value.replace(/\\n/g, '|'), {id}.selectionStart, {id}.selectionEnd, {id}.selectionDirection)"), "");
    lines(p).pop().unwrap_or_default()
}

#[test]
fn the_mouse_in_a_field() {
    run(|| {
        let mut p = laid(&format!("{FIELD}<input id=a value='unu doi trei'><textarea id=t>abc\ndefgh\nij</textarea>"));
        let (a, t) = (by_id(&p, "a"), by_id(&p, "t"));
        let go = |p: &mut Page<Arbore>, n: Node, kind: &str, x: f64, y: f64| p.mouse(kind, Some(n), x, y, 0);
        go(&mut p, a, "down", 42.0, 10.0);
        go(&mut p, a, "up", 42.0, 10.0);
        assert_eq!(said(&mut p, "a"), "unu doi trei 5 5 none");
        pass(1000);
        // Dragging selects, also backwards.
        go(&mut p, a, "down", 57.0, 10.0);
        go(&mut p, a, "move", 30.0, 10.0);
        go(&mut p, a, "move", 9.0, 10.0);
        go(&mut p, a, "up", 9.0, 10.0);
        assert_eq!(said(&mut p, "a"), "unu doi trei 1 7 backward");
        assert_eq!(p.selected(), Some(Selected { field: true, start: (a, 1), end: (a, 7), backward: true, editable: true }));
        pass(1000);
        // A press beside what is selected puts the caret there, and a second one takes the word.
        for _ in 0..2 {
            go(&mut p, a, "down", 80.0, 10.0);
            go(&mut p, a, "up", 80.0, 10.0);
        }
        assert_eq!(said(&mut p, "a"), "unu doi trei 8 12 forward");
        // The second line of a larger field.
        go(&mut p, t, "down", 17.0, 50.0);
        go(&mut p, t, "up", 17.0, 50.0);
        assert_eq!(said(&mut p, "t"), "abc|defgh|ij 6 6 none");
        go(&mut p, t, "down", 300.0, 30.0);
        go(&mut p, t, "up", 300.0, 30.0);
        assert_eq!(said(&mut p, "t"), "abc|defgh|ij 3 3 none");
    });
}

#[test]
fn keys_by_words_and_lines() {
    run(|| {
        let mut p = laid(&format!("{FIELD}<textarea id=t>unu doi\n\ntrei patru\nx</textarea><script>t.focus(); t.setSelectionRange(16, 16)</script>"));
        let mut step = |keys: &[&str], to: &str| {
            press(&mut p, keys);
            assert_eq!(said(&mut p, "t").rsplitn(4, ' ').take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" "), to, "{keys:?}");
        };
        step(&["+Control", "ArrowLeft", "-Control"], "14 14 none");
        step(&["Home"], "9 9 none");
        step(&["+Shift", "End", "-Shift"], "9 19 forward");
        // Over an empty line the place in the line is kept.
        step(&["ArrowRight"], "19 19 none");
        step(&["ArrowLeft", "ArrowLeft", "ArrowLeft", "ArrowLeft", "ArrowLeft"], "14 14 none");
        step(&["ArrowUp"], "8 8 none");
        step(&["ArrowUp"], "5 5 none");
        step(&["ArrowDown", "ArrowDown"], "14 14 none");
        step(&["ArrowDown"], "21 21 none");
        step(&["+Control", "Home", "-Control"], "0 0 none");
        step(&["+Control", "+Shift", "ArrowRight", "-Shift", "-Control"], "0 4 forward");
    });
}

#[test]
fn taking_back_in_a_field() {
    run(|| {
        let mut p = laid(&format!("{FIELD}<input id=a value='x'><script>a.focus(); a.setSelectionRange(1, 1); a.oninput = (e) => console.log(e.inputType, a.value)</script>"));
        press(&mut p, &["a", "b", " ", "c", "Backspace"]);
        lines(&mut p);
        for _ in 0..4 {
            press(&mut p, &["+Control", "z", "-Control"]);
        }
        assert_eq!(lines(&mut p), ["historyUndo xab c", "historyUndo xab ", "historyUndo xab", "historyUndo x"]);
        press(&mut p, &["+Control", "z", "y", "-Control"]);
        assert_eq!(lines(&mut p), ["historyRedo xab"]);
        // What a script has written since is not touched.
        let _ = p.run_script("a.value = 'alt'", "");
        press(&mut p, &["+Control", "z", "-Control"]);
        assert_eq!(lines(&mut p), Vec::<String>::new());
    });
}

#[test]
fn links_in_tabs_behind() {
    run(|| {
        let mut p = styled(
            "<a id=a href='/una'><b id=b>una</b></a><a id=c href='/doua' onauxclick='event.preventDefault()' onclick='if (event.ctrlKey) { event.preventDefault(); console.log(\"ctrl\") }'>doua</a><a id=d href='javascript:1'>x</a>",
        );
        let mut go = |id: &str, button: u8| {
            let n = by_id(&p, id);
            p.mouse("down", Some(n), 1.0, 1.0, button);
            p.mouse("up", Some(n), 1.0, 1.0, button);
            lines(&mut p);
            p.page_mut().world.navigations.drain(..).map(|n| (n.url, n.new_window, n.behind, n.by_user)).collect::<Vec<_>>()
        };
        let una = |new, behind| vec![("https://exemplu.ro/una".to_string(), new, behind, true)];
        assert_eq!(go("b", 1), una(true, true));
        assert_eq!(go("c", 1), []);
        assert_eq!(go("d", 1), []);
        assert_eq!(go("b", 0), una(false, false));
        p.key(true, "Control", "ControlLeft");
        let mut go = |id: &str| {
            let n = by_id(&p, id);
            p.mouse("down", Some(n), 1.0, 1.0, 0);
            p.mouse("up", Some(n), 1.0, 1.0, 0);
            lines(&mut p);
            p.page_mut().world.navigations.drain(..).map(|n| (n.url, n.new_window, n.behind, n.by_user)).collect::<Vec<_>>()
        };
        assert_eq!(go("a"), una(true, true));
        assert_eq!(go("c"), []);
    });
}

#[test]
fn what_is_left_to_the_browser() {
    run(|| {
        let mut p = styled(
            "<p id=p>text</p><p id=q oncontextmenu='return false'>fără meniu</p><input id=i><button id=b>x</button><select id=s><option>a</select><div id=e contenteditable>scris</div>\
             <script>addEventListener('keydown', (e) => { if (e.key === 's' && e.ctrlKey) e.preventDefault(); })</script>",
        );
        let [t, q, i, b, s, e] = ["p", "q", "i", "b", "s", "e"].map(|x| by_id(&p, x));
        let mut menu = |n| {
            p.mouse("down", Some(n), 1.0, 1.0, 2);
            p.mouse("up", Some(n), 1.0, 1.0, 2)
        };
        assert!(menu(t));
        assert!(!menu(q));
        let mut keys = |n: Option<Node>, l: &[&str]| {
            if let Some(n) = n {
                p.mouse("down", Some(n), 1.0, 1.0, 0);
                p.mouse("up", Some(n), 1.0, 1.0, 0);
            }
            l.iter().filter(|k| if k.starts_with('+') { p.key(true, &k[1..], ""); false } else { true }).copied().collect::<Vec<_>>().iter().map(|k| { let r = p.key(true, k, ""); p.key(false, k, ""); if r { '1' } else { '0' } }).collect::<String>()
        };
        assert_eq!(keys(Some(t), &[" ", "ArrowDown", "PageDown", "F5", "a", "Enter"]), "111111");
        assert_eq!(keys(Some(i), &[" ", "ArrowDown", "PageDown", "F5", "a", "Enter"]), "001100");
        assert_eq!(keys(Some(b), &[" ", "ArrowDown", "a", "Enter"]), "0110");
        assert_eq!(keys(Some(s), &["ArrowDown", "a", "PageDown"]), "001");
        assert_eq!(keys(Some(e), &["a", " ", "PageUp"]), "001");
        assert_eq!(keys(None, &["+Control", "b", "f", "t"]), "011");
        assert_eq!(keys(Some(t), &["+Control", "s", "f", "c", "b"]), "0101");
    });
}

#[test]
fn what_is_selected() {
    run(|| {
        let mut p = styled("<p id=p>unu <b>doi</b></p><div id=e contenteditable>scris</div><script>getSelection().selectAllChildren(p)</script>");
        let (n, e) = (by_id(&p, "p"), by_id(&p, "e"));
        assert_eq!(p.selected(), Some(Selected { field: false, start: (n, 0), end: (n, 2), backward: false, editable: false }));
        let _ = p.run_script("getSelection().collapse(e.firstChild, 2)", "");
        let text = p.page().first_child(e).unwrap();
        assert_eq!(p.selected(), Some(Selected { field: false, start: (text, 2), end: (text, 2), backward: false, editable: true }));
        let _ = p.run_script("getSelection().collapse(p, 1)", "");
        assert_eq!(p.selected(), None);
    });
}

#[test]
fn leaving_is_told_to_all() {
    run(|| {
        let mut p = styled(
            "<iframe srcdoc=\"<script>onbeforeunload = (e) => { if (parent.lucru) e.preventDefault(); }; onunload = () => parent.console.log('cadru plecat')</script>\"></iframe>\
             <script>var lucru = true; document.onvisibilitychange = () => console.log('ascuns'); onpagehide = () => console.log('pagehide'); onunload = () => console.log('unload')</script>",
        );
        lines(&mut p);
        assert!(!p.may_leave(), "what is written in the frame would be lost");
        let _ = p.run_script("lucru = false", "");
        assert!(p.may_leave());
        p.leave();
        // (The page first, then the frames in it: HTML, "unload a document and its descendants".)
        assert_eq!(lines(&mut p), ["pagehide", "ascuns", "unload", "cadru plecat"]);
    });
}

#[test]
fn a_folder_a_camera_and_a_list_asked_for_by_a_script() {
    run(|| {
        let mut p = laid("<input type=file id=a webkitdirectory><input type=file id=b accept=image/* capture=environment><select id=s><option>x</select><button id=x onclick='s.showPicker()'>lista</button>");
        let [a, b, s] = ["a", "b", "s"].map(|x| by_id(&p, x));
        for id in ["a", "b", "x"] {
            click(&mut p, id);
        }
        assert_eq!(
            p.page().world.asked,
            [
                format!("{a} Files {{ many: false, folder: true, accept: \"\", camera: \"\" }}"),
                format!("{b} Files {{ many: false, folder: false, accept: \"image/*\", camera: \"environment\" }}"),
                format!("{s} List {{ many: false }}")
            ]
        );
    });
}

/// Notices: the user presses one, the page hears it; the same tag takes the place of the old one. The network goes and comes.
#[test]
fn notices_and_the_network() {
    run(|| {
        let mut p = styled(
            "<button id=b onclick='Notification.requestPermission().then((r) => console.log(r, Notification.permission))'>x</button><script>\
             addEventListener('offline', () => console.log('fără rețea', navigator.onLine)); addEventListener('online', () => console.log('rețea', navigator.onLine));\
             function arata(t, tag) { const n = new Notification(t, { tag, data: { nr: 7 } }); for (const k of ['show', 'click', 'close']) n['on' + k] = () => console.log(t, k, n.data.nr); }</script>",
        );
        click(&mut p, "b");
        assert_eq!(lines(&mut p), ["default default"]);
        assert_eq!(p.page().world.asked, ["https://exemplu.ro notifications"]);
        p.page_mut().world.permissions.insert("notifications".into(), 2);
        p.permissions_changed();
        let _ = p.run_script("arata('unu', 'a'); arata('doi', 'a'); arata('trei', '')", "");
        let mut l = lines(&mut p);
        l.sort();
        assert_eq!(l, ["doi show 7", "trei show 7", "unu close 7", "unu show 7"]);
        assert!(p.notice("https://exemplu.ro", "doi", "a", "", false));
        assert!(p.notice("https://exemplu.ro", "trei", "", "", true));
        assert!(!p.notice("https://alt.ro", "doi", "a", "", false));
        assert_eq!(lines(&mut p), ["doi click 7", "trei close 7"]);
        p.online(false);
        p.online(false);
        p.online(true);
        assert_eq!(lines(&mut p), ["fără rețea false", "rețea true"]);
    });
}

/// A canvas given to a worker, which draws on it; what it draws is seen in the page. A picture given away is empty here.
#[test]
fn a_canvas_for_a_worker() {
    run(|| {
        let mut p = styled(
            "<canvas id=c width=2 height=2></canvas><script>const w = new Worker(URL.createObjectURL(new Blob(['onmessage = async ({ data: { o, b } }) => { const x = o.getContext(\"2d\"); x.fillStyle = \"#ff0000\"; x.fillRect(0, 0, 2, 2); postMessage([o.width, b.width, o instanceof OffscreenCanvas].join()); }'])));\
             w.onmessage = (e) => console.log(e.data);\
             createImageBitmap(new ImageData(3, 3)).then((b) => { const o = c.transferControlToOffscreen(); w.postMessage({ o, b }, [o, b]); console.log(o.width, b.width); try { w.postMessage(o, [o]) } catch (e) { console.log(e.name) } })</script>",
        );
        assert_eq!(lines(&mut p), ["0 0", "DataCloneError", "2,3,true"]);
        let c = by_id(&p, "c");
        assert_eq!(p.canvas(c).map(|(w, h, d)| (w, h, d[3])), Some((2, 2, [255, 0, 0, 255])));
    });
}

#[test]
fn sliders() {
    run(|| {
        let mut p = laid("<style>body{margin:0} input{display:block;margin:0;border:0;padding:0;width:216px;height:20px}</style><input type=range id=a min=0 max=1000 step=10><input type=range id=b disabled><script>for (const t of ['input', 'change']) addEventListener(t, (e) => console.log(t, e.target.value))</script>");
        let (a, b) = (by_id(&p, "a"), by_id(&p, "b"));
        p.mouse("down", Some(a), 108.0, 5.0, 0);
        p.mouse("move", Some(a), 158.0, 5.0, 0);
        p.mouse("move", Some(a), 900.0, 5.0, 0);
        p.mouse("up", Some(a), 900.0, 5.0, 0);
        p.mouse("down", Some(b), 10.0, 25.0, 0);
        p.mouse("up", Some(b), 10.0, 25.0, 0);
        assert_eq!(lines(&mut p), ["input 750", "input 1000", "change 1000"]);
        let _ = p.run_script("a.focus()", "");
        press(&mut p, &["PageDown", "Home", "ArrowUp"]);
        assert_eq!(lines(&mut p), ["input 900", "change 900", "input 0", "change 0", "input 10", "change 10"]);
    });
}

#[test]
fn a_page_made_larger() {
    run(|| {
        let mut p = styled("<script>const q = matchMedia('(min-resolution: 1.5dppx)'); q.onchange = () => console.log(q.matches, devicePixelRatio); console.log(q.matches, devicePixelRatio)</script>");
        p.page_mut().world.ratio = 2.0;
        p.resized();
        assert_eq!(lines(&mut p), ["false 1", "true 2"]);
    });
}

#[test]
fn keys_for_music() {
    run(|| {
        let mut p = styled(
            "<p id=p></p><script>navigator.mediaSession.setActionHandler('nexttrack', (d) => console.log('mai departe', d.action)); navigator.mediaSession.setActionHandler('seekto', (d) => console.log(d.seekTime))</script>",
        );
        assert!(p.music_key("nexttrack", 0.0));
        assert!(p.music_key("seekto", 12.5));
        assert!(!p.music_key("play", 0.0));
        let n = by_id(&p, "p");
        p.film(n, "play", 0.0);
        assert_eq!(lines(&mut p), ["mai departe nexttrack", "12.5"]);
    });
}

/// Lines made by <br>, letters taken back together, signs of two units and texts that come whole.
#[test]
fn writing_as_editors_do() {
    run(|| {
        let mut p = laid("<div id=e contenteditable><br></div><textarea id=t></textarea><script>const at = () => { const s = getSelection(); console.log(e.innerHTML.replace(/&nbsp;/g, '_'), s.anchorNode.data ?? s.anchorNode.nodeName, s.anchorOffset) }; e.focus()</script>");
        let see = |p: &mut Page<Arbore>| {
            let _ = p.run_script("at()", "");
            lines(p).pop().unwrap()
        };
        press(&mut p, &["a", "b", "c", "+Shift", "Enter", "-Shift", "d", "e", "ArrowUp"]);
        assert_eq!(see(&mut p), "abc<br>de abc 2");
        press(&mut p, &["End", "Delete"]);
        assert_eq!(see(&mut p), "abcde abc 3");
        press(&mut p, &["End", "😀", "x"]);
        assert!(see(&mut p).starts_with("abcde😀x "));
        press(&mut p, &["Backspace", "Backspace"]);
        assert!(see(&mut p).starts_with("abcde "));
        press(&mut p, &["f", "g", "+Control", "z", "-Control"]);
        assert!(see(&mut p).starts_with("abcde "));
        assert!(p.write_text("bună ziua"));
        assert!(see(&mut p).starts_with("abcdebună ziua "));
        let t = by_id(&p, "t");
        p.mouse("down", Some(t), 2.0, 40.0, 0);
        p.mouse("up", Some(t), 2.0, 40.0, 0);
        press(&mut p, &["😀"]);
        assert!(p.write_text("ă"));
        assert_eq!(said(&mut p, "t"), "😀ă 3 3 none");
    });
}

/// What libraries go by: `which` of the mouse, and no signs of a phone where the screen does not feel fingers.
#[test]
fn signs_that_libraries_go_by() {
    run(|| {
        let mut p = styled(
            "<p id=p>x</p><script>for (const t of ['mousemove', 'mousedown', 'mouseup', 'contextmenu']) p.addEventListener(t, (e) => console.log(t, e.which));\
             let t = ''; try { document.createEvent('TouchEvent') } catch (e) { t = e.name } console.log('ontouchstart' in window, 'ontouchstart' in document.documentElement, navigator.maxTouchPoints, t, new MouseEvent('mousemove', { button: 2 }).which)</script>",
        );
        let n = by_id(&p, "p");
        p.mouse("move", Some(n), 1.0, 1.0, 0);
        p.mouse("down", Some(n), 1.0, 1.0, 0);
        p.mouse("move", Some(n), 2.0, 1.0, 0);
        p.mouse("up", Some(n), 2.0, 1.0, 0);
        p.mouse("down", Some(n), 2.0, 1.0, 2);
        p.mouse("move", Some(n), 3.0, 1.0, 0);
        p.mouse("up", Some(n), 3.0, 1.0, 2);
        assert_eq!(lines(&mut p), ["false false 0 NotSupportedError 3", "mousemove 0", "mousedown 1", "mousemove 1", "mouseup 1", "mousedown 3", "mousemove 3", "mouseup 3", "contextmenu 3"]);
    });
}

/// A field that selects its text when it gets the focus keeps it so after the press that gave it the focus.
#[test]
fn a_field_that_selects_itself() {
    run(|| {
        let mut p = laid(&format!("{FIELD}<input id=a value='unu doi' onfocus='this.select()'>"));
        let a = by_id(&p, "a");
        let go = |p: &mut Page<Arbore>| {
            p.mouse("down", Some(a), 20.0, 10.0, 0);
            p.mouse("up", Some(a), 20.0, 10.0, 0);
            pass(1000);
            said(p, "a")
        };
        assert_eq!(go(&mut p), "unu doi 0 7 none");
        // (The next one finds the focus there.)
        assert_eq!(go(&mut p), "unu doi 3 3 none");
        // (All of it was selected already, and the page asks for the same again.)
        p.run_script("a.select(); a.blur()", "t").unwrap();
        assert_eq!(go(&mut p), "unu doi 0 7 none");
    });
}

/// The page as it is read to somebody who does not see it.
#[test]
fn the_page_read_aloud() {
    run(|| {
        let mut p = styled(
            "<body><h1>Magazin</h1><nav aria-label=Meniu><ul><li><a href=/a>Acasă</a><li><a href=/b><img alt=Coș></a></ul></nav>\
             <div hidden>ascuns</div><div aria-hidden=true>nespus</div>\
             <form aria-labelledby=t><h2 id=t>Comandă</h2><label>Nume <input id=n required value=Ana></label><label><input type=checkbox id=c checked> Cu <b>factură</b></label>\
             <label for=r>Parola</label><input id=r type=password value=secret aria-describedby=d><p id=d>Cel puțin 8 semne</p>\
             <select id=s aria-label=Oraș><option>Iași<option selected>Cluj</select><button disabled>Trimite</button></form>\
             <details><summary>Mai mult</summary><p>înăuntru</p></details><div id=m role=status></div><div id=e></div>",
        );
        let l = p.heard(None, true);
        let show = |h: &cyber_pagina::Heard, keys: &[&str]| {
            let mut t = format!("{} „{}”", h.role, h.name);
            if !h.description.is_empty() {
                t += &format!(" ({})", h.description);
            }
            for (k, v) in h.states.iter().filter(|s| keys.contains(&s.0.as_str())) {
                t += &format!(" {k}={v}");
            }
            t
        };
        let keys = ["level", "checked", "value", "required", "protected", "expanded", "disabled", "posinset", "setsize", "haspopup"];
        let all: Vec<String> = l.iter().map(|h| show(h, &keys)).collect();
        assert_eq!(
            all,
            ["document „”", "heading „Magazin” level=1", "text „Magazin”", "navigation „Meniu”", "list „”", "listitem „” level=1 posinset=1 setsize=2", "link „Acasă”", "text „Acasă”", "listitem „” level=1 posinset=2 setsize=2", "link „Coș”", "image „Coș”",
             "form „Comandă”", "heading „Comandă” level=2", "text „Comandă”", "html-label „”", "text „Nume”", "textbox „Nume” required=true value=Ana", "checkbox „Cu factură” checked=true",
             "html-label „”", "text „Parola”", "textbox „Parola” (Cel puțin 8 semne) protected=true", "paragraph „”", "text „Cel puțin 8 semne”", "combobox „Oraș” expanded=false value=Cluj haspopup=listbox",
             "option „Iași” posinset=1 setsize=2", "option „Cluj” posinset=2 setsize=2", "button „Trimite” disabled=true", "group „”", "html-summary „Mai mult” expanded=false", "text „Mai mult”", "status „”"]
        );
        // One alone, and what is around it.
        let n = by_id(&p, "n");
        let one = p.heard(Some(n), false);
        assert_eq!((one.len(), one[0].name.as_str()), (1, "Nume"));
        assert_eq!(p.heard(one[0].parent, false)[0].role, "html-label");
        // What changes by itself is said once.
        assert_eq!(p.news(), []);
        p.run_script("m.textContent = 'Salvat'; e.innerHTML = '<p role=alert>Parola e greșită</p>'; document.ariaNotify('Un mesaj nou', { priority: 'high' })", "t").unwrap();
        let l = p.news();
        assert_eq!(l.iter().map(|x| (x.0.as_str(), x.1)).collect::<Vec<_>>(), [("Un mesaj nou", true), ("Salvat", false), ("Parola e greșită", true)]);
        assert_eq!(p.news(), []);
    });
}

/// What the body of an answer says comes in a task of its own; a frame with `Origin-Agent-Cluster` opens; three commands are three steps back.
#[test]
fn answers_frames_and_steps_back() {
    run(|| {
        let mut p = open(
            "<textarea id=t>abc</textarea><details><summary>s</summary><p id=q>x</p></details><script>\
             (async () => { const r = new Response('a'); const l = []; const a = r.text().then(() => l.push('text')); for (let i = 0; i < 20; i++) await 0; l.push('alte'); await a; console.log(l.join());\
             t.focus(); for (const x of ['1', '2', '**3**']) { t.setSelectionRange(0, 0); document.execCommand('insertText', false, x); } document.execCommand('undo'); console.log(t.value); document.execCommand('undo'); console.log(t.value);\
             const a1 = document.createElement('a'); a1.href = 'x'; const u = a1.href; const b = document.createElement('base'); b.href = 'https://alt.ro/y/'; document.head.append(b); console.log(a1.href); b.remove(); console.log(a1.href === u) })()</script>",
        );
        assert_eq!(lines(&mut p), ["alte,text", "21abc", "1abc", "https://alt.ro/y/x", "true"]);
    });
}

/// `Cross-Origin-Embedder-Policy`: nothing of other sites comes in unasked; the page hears of it, the site too.
#[test]
fn only_what_has_asked_to_come_in() {
    run(|| {
        let at = |own: &[(&str, &str)], html: &str| {
            open_net(own, html, |r: &Request| {
                Some(match r.url.as_str() {
                    "https://alt.ro/liber" => (vec![("Cross-Origin-Resource-Policy", "cross-origin")], "da"),
                    // (A style sheet: ORB lets it come without CORS, an HTML page not.)
                    "https://alt.ro/tacut" => (vec![("Content-Type", "text/css")], "p {}"),
                    "https://alt.ro/cadru" | "https://exemplu.ro/cadru" => (vec![("Content-Type", "text/html")], "<p>da"),
                    "https://exemplu.ro/bun" => (vec![("Content-Type", "text/html"), ("Cross-Origin-Embedder-Policy", "require-corp")], "<script>fetch('https://alt.ro/tacut', { mode: 'no-cors' }).catch(() => top.postMessage('in cadru nu', '*'))</script>"),
                    "https://exemplu.ro/rapoarte" => (vec![], ""),
                    _ => return None,
                })
            })
        };
        let ask = "<script>new ReportingObserver((l) => { for (const r of l) console.log(JSON.stringify(r.body), structuredClone(r).type) }).observe(); const g = (u, o) => fetch(u, { mode: 'no-cors', ...o }).then((r) => r.type, (e) => e.name);\
                   (async () => { console.log(crossOriginEmbedderPolicy, await g('https://alt.ro/liber'), await g('https://alt.ro/tacut'), await g('/rapoarte')) })()</script>";
        assert_eq!(at(&[], ask).0, ["unsafe-none opaque opaque basic"]);
        let (l, asked) = at(&[("Cross-Origin-Embedder-Policy", "require-corp; report-to=\"r\""), ("Reporting-Endpoints", "r=\"/rapoarte\"")], ask);
        assert_eq!(l, ["{\"blockedURL\":\"https://alt.ro/tacut\",\"destination\":\"\",\"disposition\":\"enforce\",\"type\":\"corp\"} coep", "require-corp opaque TypeError basic"]);
        assert!(asked.iter().any(|u| u == "POST /rapoarte"), "{asked:?}");
        assert_eq!(at(&[("Cross-Origin-Embedder-Policy-Report-Only", "require-corp")], ask).0[1], "unsafe-none opaque opaque basic", "only tried out");
        // `credentialless`: it comes, but without cookies.
        assert_eq!(at(&[("Cross-Origin-Embedder-Policy", "credentialless")], ask).0[0], "credentialless opaque opaque basic");
        // Frames: those that are as careful as the page; one made from a text is like the page that made it.
        let frames = "<iframe src=/bun></iframe><iframe src=/cadru></iframe><iframe src=https://alt.ro/cadru></iframe><iframe srcdoc='<script>console.log(crossOriginEmbedderPolicy)</script>'></iframe>\
                      <script>onmessage = (e) => console.log(e.data); onload = () => console.log([...document.querySelectorAll('iframe')].map((f) => f.contentDocument !== null).join())</script>";
        let mut l = at(&[("Cross-Origin-Embedder-Policy", "require-corp")], frames).0;
        l.retain(|x| !x.contains(": the page "));
        l.sort();
        assert_eq!(l, ["in cadru nu", "require-corp", "true,false,false,true"]);
    });
}

/// Advertisements are written into empty frames, with scripts that come from outside and write on their own; `document.open` gives the
/// frame the address of the page that writes; a page that is made of text stops what was on its way.
#[test]
fn written_into_a_frame() {
    run(|| {
        let (l, _) = open_net(
            &[],
            "<iframe id=f></iframe><script>var order = [], d = f.contentDocument; console.log(d.compatMode, d.URL);\
             d.write('<script src=/reclama.js></scr' + 'ipt><b>dupa</b>'); d.close(); order.push(1); console.log(d.URL);\
             onload = () => { console.log(order.join(), d.body.innerHTML); const x = new f.contentWindow.XMLHttpRequest(); x.open('GET', '/nimic'); x.onabort = () => console.log('oprit'); x.send();\
               f.contentWindow.location.href = '/alta'; d.open(); console.log(d.childNodes.length, d.compatMode); d.write('<p>nou'); d.close(); setTimeout(() => console.log(f.contentDocument === d, d.body.innerHTML), 50) }</script>\
             <script>document.write('<script>order.push(0); document.write(\"<script src=/doi.js></scr\" + \"ipt><i></i>\"); console.log(document.querySelectorAll(\"i\").length)</scr' + 'ipt><i></i>')</script>",
            |r| {
                Some(match r.url.as_str() {
                    "https://exemplu.ro/reclama.js" => (vec![], "parent.order.push(2); document.write('<scr' + 'ipt>parent.order.push(3)</scr' + 'ipt><u>x</u>'); parent.order.push(4)"),
                    "https://exemplu.ro/doi.js" => (vec![], "console.log('doi', document.querySelectorAll('i').length)"),
                    _ => return None,
                })
            },
        );
        assert_eq!(l, ["BackCompat about:blank", "https://exemplu.ro/pagina.html", "0", "doi 0", "1,0,2,3,4 <u>x</u><b>dupa</b>", "0 CSS1Compat", "oprit", "true <p>nou</p>"]);
    });
}

/// What is written in an `on…` attribute sees the names of the page, not ours; `registerProtocolHandler` sends links to a page.
#[test]
fn names_in_handlers_and_links_of_other_kinds() {
    run(|| {
        let (l, asked) = open_net(
            &[],
            "<iframe name=c></iframe><script>var element = 'al paginii', form = 1</script><b id=b onclick='console.log(element, form, id, title === \"\")'></b><a id=a href='mailto:ana@exemplu.ro?subject=a b' target=c>scrie</a>\
             <script>b.click(); const no = (...x) => { try { navigator.registerProtocolHandler(...x) } catch (e) { console.log(e.name) } }; no('http', '/%s'); no('mailto', '/x'); no('mailto', 'https://alt.ro/%s'); no('web+', '/%s');\
             a.onclick = () => navigator.registerProtocolHandler('mailto', '/scrie?la=%s')</script>",
            |r| r.url.contains("/scrie").then(|| (vec![("Content-Type", "text/html")], "da")),
        );
        assert_eq!(l, ["al paginii 1 b true", "SecurityError", "SyntaxError", "SecurityError", "SecurityError"]);
        assert!(asked.is_empty());
    });
}

/// An access key ("passkey") from its making to its use: what the site gets can be checked with the public key; the private one stays
/// with the page engine. Without its word, pages do not see any of this. And `window.crypto` is there in frames too.
#[test]
fn entering_with_an_access_key() {
    run(|| {
        let open = |on: bool, chosen: Option<cyber_pagina::Chosen>, keys: Vec<(String, String)>, html: &str| {
            let mut tree = Arbore::new(true);
            tree.world.url = "https://cont.exemplu.ro/intra".into();
            tree.world.now_ms = Some(now);
            tree.world.passkeys = on;
            tree.world.chosen = chosen;
            tree.world.keys = keys;
            tree.open(html);
            let mut p = Page::new(tree, Limits { max_steps: 50_000_000, ..Limits::default() }).expect("the prelude runs");
            p.load();
            p
        };
        let mut p = open(false, None, Vec::new(), "<iframe srcdoc='<script>console.log(typeof window.crypto.subtle)</script>'></iframe><script>console.log(typeof PublicKeyCredential)</script>");
        assert_eq!(lines(&mut p), ["undefined", "object"]);
        let yes = Some(cyber_pagina::Chosen { which: 0, verified: true });
        let make = "<script>const u8 = (b) => new Uint8Array(b), no = (e) => console.log(e.name), make = (rp, n) => navigator.credentials.create({ publicKey: { challenge: u8([1, 2]), rp: { name: 'Exemplu', ...rp }, user: { id: u8([7, n]), name: 'ana' + n, displayName: 'Ana' }, pubKeyCredParams: [{ type: 'public-key', alg: -7 }], authenticatorSelection: { residentKey: 'required' } } });\
            (async () => { const c = await make({ id: 'exemplu.ro' }, 1).catch(no); if (!c) return; console.log(c.type, c.authenticatorAttachment, u8(c.rawId).length, new TextDecoder().decode(c.response.clientDataJSON));\
              await make({ id: 'alt.ro' }, 2).catch(no); await make({ id: 'ro' }, 2).catch(no);\
              const a = await navigator.credentials.get({ publicKey: { challenge: u8([9]), rpId: 'exemplu.ro', userVerification: 'required' } }), r = a.response, d = u8(r.signature), num = (i) => { const n = d[i + 1], b = d.slice(i + 2, i + 2 + n), o = u8(32); const t = b.slice(Math.max(0, n - 32)); o.set(t, 32 - t.length); return [o, i + 2 + n]; }, [x, i] = num(2), [y] = num(i);\
              const key = await crypto.subtle.importKey('spki', c.response.getPublicKey(), { name: 'ECDSA', namedCurve: 'P-256' }, true, ['verify']), hash = u8(await crypto.subtle.digest('SHA-256', r.clientDataJSON));\
              console.log(a.id === c.id, u8(r.userHandle).join(), u8(r.authenticatorData)[32], await crypto.subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, key, u8([...x, ...y]), u8([...u8(r.authenticatorData), ...hash]))) })()</script>";
        let mut p = open(true, yes, Vec::new(), make);
        let l = lines(&mut p);
        assert_eq!(l, [
            "new key exemplu.ro: ana1 (Ana)",
            "public-key platform 32 {\"type\":\"webauthn.create\",\"challenge\":\"AQI\",\"origin\":\"https://cont.exemplu.ro\",\"crossOrigin\":false}",
            "SecurityError",
            "SecurityError",
            "key exemplu.ro: ana1 (Ana)",
            "true 7,1 5 true",
        ]);
        let keys = p.page_mut().world.keys.clone();
        assert_eq!(keys.len(), 1);
        // The user says no; another site has nothing here, and he is told so.
        let mut p = open(true, None, keys.clone(), make);
        assert_eq!(lines(&mut p), ["new key exemplu.ro: ana1 (Ana)", "NotAllowedError"]);
        let mut p = open(true, yes, keys, "<script>navigator.credentials.get({ publicKey: { challenge: new Uint8Array(1) } }).catch((e) => console.log(e.name))</script>");
        p.page_mut().world.lines.retain(|l| !l.is_empty());
        assert_eq!(lines(&mut p)[0], "key cont.exemplu.ro: ");
    });
}

/// What the browser gives to a page in a frame is made of that page's own classes: libraries ask `instanceof` before they trust it.
#[test]
fn a_frame_gets_things_of_its_own() {
    run(|| {
        let inside = "<b id=b>x</b><script>const t = (f) => { try { f() } catch (e) { return e instanceof TypeError || e instanceof DOMException } };\
             b.onclick = (e) => console.log('click', e instanceof MouseEvent, e.constructor === PointerEvent); b.click();\
             console.log('erori', t(() => Object.getOwnPropertyDescriptor(Element.prototype, 'id').get.call({})), t(() => new URL('x')), t(() => document.querySelector('[')));\
             const s = document.createElement('script'); s.src = '/nu.js'; s.onerror = (e) => console.log('script', e instanceof Event); document.body.append(s);\
             crypto.subtle.digest('SHA-256', new Uint8Array(1)).then((x) => console.log('suma', x instanceof ArrayBuffer, typeof window.crypto.randomUUID()));\
             onload = (e) => console.log('load', e instanceof Event)</script>";
        let html = format!("<iframe src=/cadru></iframe><script>{}</script>", "addEventListener('load', () => document.querySelector('iframe').contentDocument.querySelector('b').click())");
        let inside: &'static str = Box::leak(inside.to_string().into_boxed_str());
        let (l, _) = open_net(&[], &html, |r| r.url.ends_with("/cadru").then(|| (vec![("Content-Type", "text/html")], inside)));
        let mut l: Vec<_> = l.into_iter().filter(|x| !x.contains("nu.js")).collect();
        l.sort();
        assert_eq!(l, ["click true true", "click true true", "erori true true true", "load true", "script true", "suma true string"]);
    });
}

/// A frame of another site keeps its things apart for each page around it, has no cookies in a browser that refuses them, and may ask
/// for what is its own (`document.requestStorageAccess`).
#[test]
fn what_frames_of_other_sites_keep() {
    fn files(url: &str) -> Option<Resource> {
        let body = "<script>const say = (...x) => parent.postMessage(x.join(), '*'); addEventListener('message', async (e) => { if (e.data !== 'cere') return;\
              localStorage.setItem('a', 1);\
              const before = document.cookie + '|' + await document.hasStorageAccess();\
              const h = await document.requestStorageAccess({ all: true }).catch((e) => say(before, e.name));\
              if (!h) return;\
              h.localStorage.setItem('b', 2);\
              say(before, document.cookie, await document.hasStorageAccess(), localStorage.length, localStorage.a, h.localStorage.length, h.localStorage.b, h.localStorage.a); });</script>";
        (url == "https://alt.ro/cadru").then(|| Resource { url: String::new(), content_type: "text/html".into(), body: body.into() })
    }
    run(|| {
        let try_it = |apart: bool, answer: u8| {
            let mut tree = Arbore::new(true);
            tree.world.url = "https://exemplu.ro/".into();
            tree.world.now_ms = Some(now);
            tree.world.load = Some(files);
            tree.world.apart = apart;
            tree.world.permissions.insert("storage-access".into(), answer);
            tree.set_cookie("https://alt.ro/", "cont=ana; Secure; SameSite=None");
            tree.open("<iframe src=https://alt.ro/cadru></iframe><script>onmessage = (e) => console.log(e.data); onload = () => frames[0].postMessage('cere', '*')</script>");
            let mut p = Page::new(tree, Limits { max_steps: 50_000_000, ..Limits::default() }).expect("the prelude runs");
            p.load();
            lines(&mut p).join(" ")
        };
        assert_eq!(try_it(true, 2), "|false,cont=ana,true,1,1,1,2,");
        assert_eq!(try_it(true, 0), "|false,NotAllowedError");
        assert_eq!(try_it(false, 2), "cont=ana|true,cont=ana,true,1,1,1,2,");
    });
}

/// "Continue with …" through the browser's own window: the provider does not learn for whom he is asked until the user has chosen, the
/// page learns nothing until then either; a page engine that does not want it has pages without it.
#[test]
fn entering_with_an_account_kept_elsewhere() {
    run(|| {
        let open = |on: bool, answer: cyber_pagina::AccountAnswer| {
            let mut tree = Arbore::new(true);
            tree.world.url = "https://exemplu.ro/".into();
            tree.world.now_ms = Some(now);
            tree.world.accounts = on;
            tree.world.all = true;
            tree.open("<script>console.log(typeof IdentityCredential, typeof navigator.login);\
                navigator.credentials.get({ identity: { context: 'continue', providers: [{ configURL: 'https://conturi.alt.ro/date.json', clientId: '77', nonce: 'x' }] } })\
                  .then((c) => console.log(c.type, c.token, c.isAutoSelected, c.configURL), (e) => console.log(e.name))</script>");
            let mut p = Page::new(tree, Limits { max_steps: 50_000_000, ..Limits::default() }).expect("the prelude runs");
            p.load();
            let (mut log, mut asked) = (Vec::new(), Vec::new());
            for _ in 0..20 {
                log.extend(lines(&mut p));
                p.page_mut().world.lines.clear();
                let now: Vec<Request> = p.page_mut().world.requests.drain(..).collect();
                if now.is_empty() {
                    if p.page().world.account_windows.len() != 1 {
                        break;
                    }
                    assert!(p.account_answer(answer) == ());
                    continue;
                }
                for r in now {
                    let has = |k: &str| r.headers.iter().find(|h| h.0.eq_ignore_ascii_case(k)).map_or("-", |h| h.1.as_str()).to_string();
                    asked.push(format!("{} {} cookies:{} Origin:{} Referer:{} {} {}", r.method, r.url, r.cookies, has("origin"), has("referer"), has("sec-fetch-site"), r.body.as_deref().map_or(String::new(), |b| String::from_utf8_lossy(b).into())));
                    let body = match r.url.as_str() {
                        "https://alt.ro/.well-known/web-identity" => r#"{"provider_urls":["https://conturi.alt.ro/date.json"]}"#,
                        "https://conturi.alt.ro/date.json" => r#"{"accounts_endpoint":"/conturi","id_assertion_endpoint":"/dovada","login_url":"/intra","branding":{"name":"Alt"}}"#,
                        "https://conturi.alt.ro/conturi" => r#"{"accounts":[{"id":"5","name":"Ana","email":"ana@alt.ro"}]}"#,
                        _ => r#"{"token":"dovada-ei"}"#,
                    };
                    let headers = [("Content-Type", "application/json"), ("Access-Control-Allow-Origin", "https://exemplu.ro"), ("Access-Control-Allow-Credentials", "true")];
                    p.response(r.id, Ok(Response { status: 200, status_text: "OK".into(), headers: headers.iter().map(|h| (h.0.into(), h.1.into())).collect(), body: body.into() }));
                }
            }
            (log, asked, p.page().world.account_windows.clone())
        };
        use cyber_pagina::AccountAnswer::{No, This};
        assert_eq!(open(false, No).0, ["undefined undefined", "NotSupportedError"]);
        let (log, asked, windows) = open(true, This(0));
        assert_eq!(log, ["function object", "identity dovada-ei false https://conturi.alt.ro/date.json"]);
        assert_eq!(asked, [
            "GET https://alt.ro/.well-known/web-identity cookies:false Origin:- Referer:- cross-site ",
            "GET https://conturi.alt.ro/date.json cookies:false Origin:- Referer:- cross-site ",
            "GET https://conturi.alt.ro/conturi cookies:true Origin:- Referer:- cross-site ",
            "POST https://conturi.alt.ro/dovada cookies:true Origin:https://exemplu.ro Referer:- cross-site client_id=77&nonce=x&account_id=5&disclosure_text_shown=true&is_auto_selected=false&mode=passive&fields=name%2Cemail%2Cpicture&disclosure_shown_for=name%2Cemail%2Cpicture",
        ]);
        assert_eq!(windows.len(), 2);
        assert!(windows[0].starts_with("Choose { site: \"exemplu.ro\", around: \"\", context: \"continue\", accounts: [Account { name: \"Ana\", email: \"ana@alt.ro\"") && windows[1] == "None", "{windows:?}");
        let (log, asked, _) = open(true, No);
        assert_eq!((log[1].as_str(), asked.len()), ("NetworkError", 3));
    });
}

/// Enter in a field of a form that stands in a frame (many sites put their sign-in there) sends the form, and the page in the frame gets bytes of its own.
#[test]
fn enter_in_a_frame() {
    run(|| {
        let inside = "<form onsubmit='return false'><input id=a><button id=b>Intra</button></form><script>onsubmit = (e) => parent.say('trimis', e.submitter.id, e instanceof SubmitEvent);\
            a.focus(); new Blob(['x']).arrayBuffer().then((x) => parent.say('octeti', x instanceof ArrayBuffer));\
            const r = new XMLHttpRequest(); r.open('GET', URL.createObjectURL(new Blob(['x']))); r.responseType = 'arraybuffer'; r.onload = () => parent.say('xhr', r.response instanceof ArrayBuffer); r.send();</script>";
        let mut p = open(&format!("<script>say = (...x) => console.log(x.join(' '))</script><iframe srcdoc=\"{}\"></iframe>", inside.replace('"', "&quot;")));
        let mut l = lines(&mut p);
        p.page_mut().world.lines.clear();
        p.key(true, "Enter", "Enter");
        p.key(false, "Enter", "Enter");
        l.extend(lines(&mut p));
        l.sort();
        assert_eq!(l, ["octeti true", "trimis b true", "xhr true"]);
    });
}

/// Small things that every big browser has; pages count on them without asking (found with real libraries, session 31).
#[test]
fn what_every_browser_has() {
    run(|| {
        let mut p = open(r#"<map id=m><area></map><svg id=s><g id=g></g></svg><div id=x style="width:10px"></div><script>
            const t = (f) => { try { console.log(String(f())); } catch (e) { console.log(e.name); } };
            t(() => fetch.toString()); t(() => /native code/.test(HTMLElement) && /native code/.test(document.createElement));
            t(() => { const c = getComputedStyle(x); return [c.perspective, c.translate, c.zIndex, c.maxWidth, c.borderTopWidth, c.willChange]; });
            t(() => { x.style.aspectRatio = '16/9'; x.style.opacity = '50%'; x.style.paintOrder = 'fill stroke'; return x.style.cssText; });
            t(() => { x.style.aspectRatio = 'mare'; let n = 0; for (const k in x.style) if (k === 'color' || k === 'webkitTransform') n++; return [x.style.aspectRatio, n]; });
            t(() => document.all ? 'vechi' : [typeof document.all, document.all == null, document.all.length > 5, document.all('x') === x, document.all.x === x, Object(document.all) === document.all]);
            t(() => { const o = {}; Error.captureStackTrace(o); return typeof o.stack; }); t(() => Error.captureStackTrace(1));
            t(() => { x.part.add('a', 'b'); return x.getAttribute('part') + m.areas.length; });
            t(() => [g.nearestViewportElement === s, s.zoomAndPan, navigator.getGamepads().length, String(external), new WheelEvent('wheel', { deltaY: 100 }).wheelDelta]);
            t(() => { CSS.registerProperty({ name: '--a', syntax: '<length>', inherits: false, initialValue: '3px' }); const c = getComputedStyle(x), l = [c.getPropertyValue('--a')]; x.style.setProperty('--a', '2em'); l.push(c.getPropertyValue('--a')); x.style.setProperty('--a', 'red'); l.push(c.getPropertyValue('--a')); return l; });
            t(() => CSS.registerProperty({ name: '--a', syntax: '*', inherits: true })); t(() => CSS.registerProperty({ name: '--b', syntax: '<mare>', inherits: true, initialValue: '1' }));
            navigator.mediaDevices.getUserMedia({ audio: true }).catch((e) => { console.log(e.name); return navigator.requestMediaKeySystemAccess('com.x', [{}]); }).catch((e) => console.log(e.name));
            addEventListener('keydown', (e) => console.log(e.key, e.keyCode));
        </script>"#);
        let l = lines(&mut p);
        assert_eq!(l, ["function fetch() { [native code] }", "true", "none,none,auto,none,0px,auto", "width: 10px; aspect-ratio: 16 / 9; opacity: 0.5; paint-order: fill;", "16 / 9,2",
            "undefined,true,true,true,true,true", "string", "TypeError", "a b1", "true,2,4,[object External],100", "3px,32px,3px", "InvalidModificationError", "SyntaxError", "NotFoundError", "NotSupportedError"]);
        p.page_mut().world.lines.clear();
        for (key, code) in [("(", ""), ("{", ""), ("(", "Digit9"), ("a", "KeyA"), ("ș", "Semicolon"), ("5", "Numpad5"), ("ArrowDown", "ArrowDown")] {
            p.key(true, key, code);
        }
        assert_eq!(lines(&mut p), ["( 57", "{ 219", "( 57", "a 65", "ș 186", "5 101", "ArrowDown 40"]);
    });
}

/// `document.all` of a page that is gone does not stay behind, and the new one is as hidden as the first.
#[test]
fn many_documents_with_all() {
    run(|| {
        let mut p = open("<script>let bad = 0; for (let i = 0; i < 300; i++) { const d = new DOMParser().parseFromString('<p id=a>x', 'text/html'); if (d.all || typeof d.all !== 'undefined' || d.all.a.textContent !== 'x') bad++; if (!{} || typeof [] !== 'object') bad++; } console.log(bad);</script>");
        assert_eq!(lines(&mut p), ["0"]);
    });
}

fn press_at(p: &mut Page<Arbore>, keys: &[(&str, &str)]) {
    for (key, code) in keys {
        p.key(true, key, code);
        p.key(false, key, code);
    }
}

/// What a user does, found by comparing every event with Chromium (`tools/gesturi/`, session 32).
#[test]
fn gestures_as_everywhere() {
    run(|| {
        let mut p = open(r#"<form id=f><input id=a><input id=b value="doi"></form><form id=g><input id=c></form><label id=l for=b>nume</label><input id=s type=password value=secret>
            <button id=o disabled><i id=i>x</i></button><select id=m multiple><option>1<option>2<option>3</select><input id=n type=number value=1><input id=r readonly value=link><script>
            for (const x of document.forms) x.onsubmit = () => { console.log('trimis', x.id); return false; };
            s.oncopy = () => console.log('copiat'); o.onclick = o.onmousedown = () => console.log('apasat'); i.onclick = () => console.log('copilul');
            b.onselect = () => console.log('ales', b.selectionStart, b.selectionEnd); n.onbeforeinput = (e) => console.log(e.inputType, e.data);
            m.onchange = () => console.log([...m.selectedOptions].map((x) => x.text).join('+')); a.focus();</script>"#);
        // Two fields and no button: Enter sends nothing; one field: it does. Tab selects what is there.
        press_at(&mut p, &[("Enter", "Enter"), ("Tab", "Tab")]);
        let (c, l, s, i, m, n, r) = (by_id(&p, "c"), by_id(&p, "l"), by_id(&p, "s"), by_id(&p, "i"), by_id(&p, "m"), by_id(&p, "n"), by_id(&p, "r"));
        let click = |p: &mut Page<Arbore>, el| for what in ["move", "down", "up"] {
            p.mouse(what, Some(el), 5.0, 5.0, 0);
        };
        click(&mut p, c);
        press_at(&mut p, &[("Enter", "Enter")]);
        assert_eq!(lines(&mut p), ["trimis g", "ales 0 3"]);
        // A press on the name of a field gives it the keys.
        click(&mut p, l);
        press_at(&mut p, &[("End", "End"), ("x", "KeyX")]);
        p.page_mut().world.lines.clear();
        // What is hidden is not copied; nothing happens on a disabled button, but what is in it hears.
        click(&mut p, s);
        p.key(true, "Control", "ControlLeft");
        press_at(&mut p, &[("a", "KeyA"), ("c", "KeyC")]);
        p.key(false, "Control", "ControlLeft");
        click(&mut p, i);
        assert_eq!(lines(&mut p), ["copilul"]);
        // Lines of a list, with Shift; the arrows of a number say what they will write.
        click(&mut p, m);
        press_at(&mut p, &[("Home", "Home"), ("ArrowDown", "ArrowDown")]);
        p.key(true, "Shift", "ShiftLeft");
        press_at(&mut p, &[("ArrowDown", "ArrowDown")]);
        p.key(false, "Shift", "ShiftLeft");
        click(&mut p, n);
        press_at(&mut p, &[("ArrowUp", "ArrowUp")]);
        assert_eq!(lines(&mut p).iter().filter(|l| !l.is_empty()).map(String::as_str).collect::<Vec<_>>(), ["1", "2", "2+3", "insertText 2"]);
        // Ctrl+A in a field that is only read.
        click(&mut p, r);
        p.key(true, "Control", "ControlLeft");
        press_at(&mut p, &[("a", "KeyA")]);
        p.key(false, "Control", "ControlLeft");
        assert!(matches!(p.selected(), Some(Selected { field: true, start: (_, 0), end: (_, 4), .. })));
    });
}

/// Keys: which of two, held down, the keys without letters; deleting at the beginning of a field.
#[test]
fn keys_say_everything() {
    run(|| {
        let mut p = open("<input id=a value='unu doi'><script>a.focus(); addEventListener('keydown', (e) => console.log(e.key, e.keyCode, e.location, e.repeat)); addEventListener('input', () => console.log(a.value));</script>");
        for (key, code) in [("F5", "F5"), ("Shift", "ShiftRight"), ("1", "Numpad1"), ("CapsLock", "CapsLock"), ("Insert", "Insert")] {
            p.key(true, key, code);
            p.key(false, key, code);
        }
        p.key(true, "x", "KeyX");
        p.key(true, "x", "KeyX");
        p.key(false, "x", "KeyX");
        assert_eq!(lines(&mut p), ["F5 116 0 false", "Shift 16 2 false", "1 97 3 false", "1unu doi", "CapsLock 20 0 false", "Insert 45 0 false", "x 88 0 false", "1xunu doi", "x 88 0 true", "1xxunu doi"]);
        press_at(&mut p, &[("Home", "Home")]);
        p.key(true, "Control", "ControlLeft");
        press_at(&mut p, &[("Backspace", "Backspace")]);
        p.key(false, "Control", "ControlLeft");
        press_at(&mut p, &[("y", "KeyY")]);
        assert_eq!(lines(&mut p).last().unwrap(), "y1xxunu doi");
    });
}

/// The focus of the window itself, and Tab that goes out of the page and comes back.
#[test]
fn focus_of_the_window() {
    run(|| {
        let mut p = open("<input id=a><input id=b><script>for (const t of ['focus', 'blur']) { addEventListener(t, (e) => console.log(t, e.target === window ? 'fereastra' : e.target.id, document.hasFocus()), true); } a.focus();</script>");
        p.window_has_keys(false);
        p.window_has_keys(true);
        assert_eq!(lines(&mut p), ["focus a true", "blur a false", "blur fereastra false", "focus fereastra true", "focus a true"]);
        p.page_mut().world.lines.clear();
        p.page_mut().world.edge = true;
        press_at(&mut p, &[("Tab", "Tab"), ("Tab", "Tab")]);
        p.focus_comes(true);
        let l = lines(&mut p);
        assert_eq!(l, ["blur a true", "focus b true", "blur b true", "blur fereastra false", "focus fereastra true", "focus b true"]);
    });
}

/// Dates and hours written with the keys, in the order of the user's language.
#[test]
fn dates_are_written() {
    run(|| {
        let mut p = open("<input id=a type=date><input id=t type=time value=23:59><script>onchange = (e) => console.log(e.target.value || '-', e.target.validity.badInput); a.focus();</script>");
        let (a, t) = (by_id(&p, "a"), by_id(&p, "t"));
        assert_eq!(p.date_shown(a), Some(("zz.ll.aaaa".into(), 0, 2)));
        for d in "1412".chars() {
            let d = d.to_string();
            press_at(&mut p, &[(&d, &format!("Digit{d}"))]);
        }
        assert_eq!(p.date_shown(a), Some(("14.12.aaaa".into(), 6, 10)));
        for d in "2026".chars() {
            let d = d.to_string();
            press_at(&mut p, &[(&d, &format!("Digit{d}"))]);
        }
        press_at(&mut p, &[("ArrowLeft", "ArrowLeft"), ("ArrowUp", "ArrowUp"), ("Backspace", "Backspace")]);
        assert_eq!(lines(&mut p), ["0002-12-14 false", "0020-12-14 false", "0202-12-14 false", "2026-12-14 false", "2026-01-14 false", "- true"]);
        // Through the year and the little calendar, to the next field.
        press_at(&mut p, &[("Tab", "Tab"), ("Tab", "Tab"), ("Tab", "Tab"), ("ArrowUp", "ArrowUp")]);
        assert_eq!(lines(&mut p), ["00:59 false"]);
        assert_eq!(p.date_shown(t), Some(("00:59".into(), 0, 2)));
    });
}

/// `startViewTransition` changes the page and keeps its promises in order; a text is read aloud by the voices of the page engine.
#[test]
fn transitions_and_voices() {
    run(|| {
        let mut p = open("<p id=x>1</p><button id=b>citește</button><script>
            const l = (n) => (v) => console.log(n, v?.name ?? ''), t = document.startViewTransition(async () => { x.textContent = '2'; });
            console.log(x.textContent, document.activeViewTransition === t);
            t.updateCallbackDone.then(l('schimbat')); t.ready.then(l('gata')); t.finished.then(() => {
              console.log(x.textContent, document.activeViewTransition);
              const a = document.startViewTransition(() => {}), b = document.startViewTransition({ update() {}, types: ['in'] });
              a.ready.catch(l('oprit')); b.ready.then(() => console.log([...b.types].join()));
            });
            b.onclick = () => { const u = new SpeechSynthesisUtterance('Bună ziua'); u.lang = 'ro'; for (const k of ['start', 'end', 'error']) u['on' + k] = (e) => console.log(k, e.error ?? ''); speechSynthesis.speak(u); };
        </script>");
        assert_eq!(lines(&mut p), ["1 true", "schimbat ", "gata ", "2 null", "oprit AbortError", "in"].map(String::from));
        let b = by_id(&p, "b");
        p.mouse("down", Some(b), 5.0, 5.0, 0);
        p.mouse("up", Some(b), 5.0, 5.0, 0);
        p.page_mut().world.lines.clear();
        assert!(p.page().world.said.is_empty());
        assert_eq!(lines(&mut p), ["error synthesis-unavailable"]);
        p.page_mut().world.voices = vec![cyber_pagina::Voice { uri: "ana".into(), name: "Ana".into(), lang: "ro-RO".into() }];
        p.mouse("down", Some(b), 5.0, 5.0, 0);
        p.mouse("up", Some(b), 5.0, 5.0, 0);
        let (id, text) = p.page_mut().world.said.pop().unwrap();
        assert_eq!(text, "Bună ziua");
        p.said(id, "start", 0, 0);
        p.said(id, "end", 0, 0);
        assert_eq!(lines(&mut p), ["start ", "end "]);
    });
}

/// What errors say: libraries decide by these texts whether to try again, or to load the page anew (`tools/scene/liste/erori.html`, session 32).
#[test]
fn errors_say_the_usual() {
    run(|| {
        let mut p = open("<p id=p></p><script>
            const t = (f) => { try { f(); } catch (e) { console.log(`${e.name}: ${e.message}`); } };
            t(() => p.removeChild(document.body)); t(() => p.append2()); t(() => new URL('x')); t(() => document.querySelector('[')); t(() => p.classList.add('a b')); t(() => p.setAttribute('a'));
            t(() => JSON.parse('<html>')); t(() => undefined.x); t(() => { const { a } = null; });
            fetch('http://altul.ro:1/x').catch((e) => console.log(e.message)); import('https://exemplu.ro/nu.js').catch((e) => console.log(e.message)); import('react').catch((e) => console.log(e.message));
            const c = new AbortController(); c.abort(); console.log(c.signal.reason.message);
        </script>");
        let waiting: Vec<u32> = p.page_mut().world.requests.drain(..).map(|r| r.id).collect();
        for id in waiting {
            p.response(id, Err("nothing there".into()));
        }
        let mut l = lines(&mut p);
        let later = l.split_off(10);
        assert_eq!(l, ["NotFoundError: Failed to execute 'removeChild' on 'Node': The node to be removed is not a child of this node.", "TypeError: p.append2 is not a function", "TypeError: Failed to construct 'URL': Invalid URL",
            "SyntaxError: Failed to execute 'querySelector' on 'Document': '[' is not a valid selector.", "InvalidCharacterError: Failed to execute 'add' on 'DOMTokenList': The token provided ('a b') contains HTML space characters, which are not valid in tokens.",
            "TypeError: Failed to execute 'setAttribute' on 'Element': 2 arguments required, but only 1 present.", "SyntaxError: Unexpected token '<', \"<html>\" is not valid JSON", "TypeError: Cannot read properties of undefined (reading 'x')",
            "TypeError: Cannot destructure property 'a' of 'null' as it is null.", "signal is aborted without reason"]);
        for text in ["Failed to fetch", "Failed to fetch dynamically imported module: https://exemplu.ro/nu.js", "Failed to resolve module specifier 'react'"] {
            assert!(later.iter().any(|x| x == text), "{text}: {later:?}");
        }
    });
}

/// Selectors: what is wrong is said to be wrong, what is right is written back as the standard writes it; a host seen from inside its tree; what lies over the page.
#[test]
fn selectors_are_whole() {
    run(|| {
        let mut p = open("<style id=s></style><main id=m><dialog id=d><button id=b>x</button></dialog><video id=v></video><h2 id=h>t</h2><div id=c class='card-mare' lang=ro-RO></div></main><script>
            const back = (t) => { try { s.sheet.insertRule(t + '{}'); const r = s.sheet.cssRules[0].selectorText; s.sheet.deleteRule(0); return r; } catch (e) { return e.name; } };
            console.log(['DIV>.a~#b', '*|*:not( *|* )', '[a=b  I]', ':nth-child( -1N + 3 of .x,.y )', ':is(.a, 12,)', 'a:BEFORE', '::slotted(b):hover', ':state()', '::part(a b):focus', '|a [|b]', ':host(:is(.a .b))', ':not(.a, :nu)', ':heading(1, +2)', '.foo-*'].map(back).join(' | '));
            console.log(['a::before', ':is(12)', ':nth-child(n-+1)', '::-webkit-nu', ':has(:has(a))', ':-moz-x'].map((t) => CSS.supports(`selector(${t})`)).join());
            console.log(m.matches(':has(:heading(2)):not(:has(h3))'), v.matches(':paused:not(:playing)'), c.matches('.card-*:lang(ro)'), c.matches(':lang(en)'));
            c.attachShadow({ mode: 'open' }).innerHTML = '<b id=i>y</b>';
            const i = c.shadowRoot.getElementById('i'); const q = (t) => c.shadowRoot.querySelector(t) === i; console.log(q(':host > b'), q(':host(.card-mare) b'), q(':host(.alt) b'), q(':not(div) > b'), q(':host:has(#i) > b'));
            d.showModal(); b.focus(); console.log(d.matches(':focus-within'), m.matches(':focus-within'));
            m.append(b); console.log(document.activeElement === document.body);
        </script>");
        let l = lines(&mut p);
        assert_eq!(l, ["div > .a ~ #b | :not(*) | [a=\"b\" i] | :nth-child(-n+3 of .x, .y) | :is(.a, 12, ) | a::before | SyntaxError | SyntaxError | ::part(a b):focus | |a [b] | :host(:is(.a .b)) | SyntaxError | :heading(1, 2) | .foo-*",
            "true,false,false,false,false,false", "true true true false", "true true false false true", "true false", "true"]);
    });
}

/// The mouse over a picture with a map, over a page that changes; what hears `:active`; Tab after the focused element is gone; a pen.
#[test]
fn pointers_know_where_they_are() {
    run(|| {
        let mut p = open("<button id=a>1</button><button id=b>2</button><button id=c>3</button><input id=r type=range><script>
            b.onpointerdown = (e) => console.log(b.matches(':active'), e.pointerType, e.pressure, e.tiltX);
            b.onclick = () => { b.remove(); console.log(document.activeElement === document.body); };
            c.onfocus = () => console.log('c', c.matches(':focus-visible'));
        </script>");
        let b = by_id(&p, "b");
        p.pen(Some((0.75, 30.0, 0.0)));
        p.mouse("down", Some(b), 5.0, 5.0, 0);
        p.mouse("up", Some(b), 5.0, 5.0, 0);
        p.pen(None);
        p.key(true, "Tab", "Tab");
        assert_eq!(lines(&mut p), ["true pen 0.75 30", "true", "c true"]);
    });
}

/// Words one by one, as the other browsers count them; what is selected, as text; rows of boxes are lines of their own.
#[test]
fn words_and_what_is_chosen() {
    run(|| {
        let mut p = open("<p id=p>foo.bar 5,09 don't 12:20, (x)</p><ul id=u><li>unu <li><p>doi</p><li>trei</ul><table id=t><tr><td>a<td>b<tr><td>c</table><script>
            const s = getSelection(), t = p.firstChild, stops = (dir, from) => { s.collapse(t, from); const l = []; for (let i = 0; i < 20; i++) { const a = s.focusOffset; s.modify('move', dir, 'word'); if (s.focusNode !== t || s.focusOffset === a) break; l.push(s.focusOffset); } return l.join(); };
            console.log(stops('forward', 0)); console.log(stops('backward', t.length));
            s.selectAllChildren(u); console.log(JSON.stringify(s.toString())); s.selectAllChildren(document.getElementById('t')); console.log(JSON.stringify(s.toString()));
        </script>");
        assert_eq!(lines(&mut p), ["3,4,7,12,18,21,22,24,25,27,28,29", "28,27,26,24,22,21,19,13,8,4,3,0", "\"unu\\ndoi\\n\\ntrei\"", "\"a\\tb\\nc\""]);
    });
}

/// What is under the mouse in a drawing: the shape, its line, what cuts it, what is turned; and where the mouse is in the units of the drawing.
#[test]
fn shapes_under_the_mouse() {
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "http://exemplu.ro/".into();
        tree.world.now_ms = Some(now);
        tree.world.styled = true;
        tree.world.laid = true;
        tree.open("<style>body { margin: 0 } svg { display: block } .css { r: 10px }</style><svg id=s width=200 height=200 viewBox='0 0 100 100'><defs><clipPath id=k><rect width=5 height=100></rect></clipPath><g id=two><rect x=80 y=80 width=10 height=10></rect></g></defs>
            <rect id=line x=10 y=10 width=20 height=20 fill=none stroke=red stroke-width=4></rect><g transform='rotate(90)'><rect id=turned x=10 y=-60 width=10 height=20></rect></g>
            <circle id=round class=css cx=80 cy=20 r=1></circle><rect id=cut x=0 y=70 width=40 height=10 clip-path='url(#k)'></rect><use id=u href='#two'></use><rect id=off x=50 y=50 width=10 height=10 pointer-events=none></rect></svg>
            <script>const at = (x, y) => document.elementFromPoint(x, y).id;
            console.log(at(20, 40), at(40, 40), at(100, 30), at(160, 25), at(145, 25), at(5, 150), at(40, 150), at(170, 170), at(110, 110));
            const p = s.createSVGPoint(); p.x = 50; p.y = 30; const q = p.matrixTransform(s.getScreenCTM().inverse()); console.log(q.x, q.y, s.createSVGMatrix().translate(3, 4).multiply(s.createSVGMatrix().scale(2)).e);
            s.onmousemove = (e) => console.log(e.target.id); line.setAttribute('x', 12);</script>");
        let mut p = Page::new(tree, Limits { max_steps: 20_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        let s = by_id(&p, "s");
        p.mouse("move", Some(s), 24.0, 40.0, 0);
        p.mouse("move", Some(s), 100.0, 30.0, 0);
        assert_eq!(lines(&mut p), ["line s turned round s cut s u s", "25 15 3", "line", "turned"]);
    });
}

/// No name is given twice to a function of the prelude: the second would silently take the place of the first.
#[test]
fn every_function_has_its_name() {
    let list = include_str!("../src/bridge.rs");
    let list = &list[list.find("const PRELUDE").unwrap()..];
    let mut text = String::from("function all() {");
    for f in list[..list.find("];").unwrap()].split("include_str!(\"").skip(1) {
        text.push_str(&std::fs::read_to_string(format!("src/{}", &f[..f.find('"').unwrap()])).unwrap());
        text.push('\n');
    }
    text.push('}');
    let run = move || {
        use cyber_js::ast::Stmt;
        fn look(body: &[Stmt], twice: &mut Vec<String>) {
            let mut seen = std::collections::HashSet::new();
            for s in body {
                match s {
                    Stmt::Function(f) => {
                        if !seen.insert(f.name.clone()) {
                            twice.extend(f.name.clone());
                        }
                        look(&f.body, twice);
                    }
                    Stmt::Block(b) => look(b, twice),
                    _ => {}
                }
            }
        }
        let Ok(program) = cyber_js::parser::parse_program(text.as_str(), false, 100_000) else { panic!("the prelude is not read") };
        let mut twice = Vec::new();
        look(&program.body, &mut twice);
        assert!(twice.is_empty(), "{twice:?}");
    };
    std::thread::Builder::new().stack_size(512 << 20).spawn(run).unwrap().join().unwrap();
}

/// `focusgroup`: the arrows go through the group, Tab sees it as one stop and comes back where it was.
#[test]
fn groups_of_buttons() {
    run(|| {
        let mut p = open("<button id=a>a</button><div focusgroup='toolbar wrap'><button id=b>b</button><button id=c>c</button><span focusgroup=none><button id=n>n</button></span><button id=d>d</button></div>
            <table focusgroup='grid rowflow'><tr><td id=t1 tabindex=0><td id=t2 tabindex=0><tr><td id=t3 tabindex=0><td id=t4 tabindex=0></table><script>
            for (const x of document.querySelectorAll('[id]')) x.onfocus = () => console.log(x.id); a.focus();</script>");
        press_at(&mut p, &[("Tab", "Tab"), ("ArrowRight", "ArrowRight"), ("ArrowRight", "ArrowRight"), ("ArrowRight", "ArrowRight"), ("ArrowLeft", "ArrowLeft"), ("ArrowLeft", "ArrowLeft"), ("Tab", "Tab"), ("Tab", "Tab"), ("Tab", "Tab")]);
        assert_eq!(lines(&mut p).join(" "), "a b c d b d c n d t1");
        press_at(&mut p, &[("ArrowRight", "ArrowRight"), ("ArrowRight", "ArrowRight"), ("ArrowDown", "ArrowDown"), ("ArrowUp", "ArrowUp")]);
        assert_eq!(lines(&mut p).join(" "), "t2 t3 t1");
    });
}

/// An animation that follows the scrolling of a box: from a style sheet and from a script; nothing runs while nobody scrolls.
#[test]
fn animations_along_the_scroll() {
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "http://exemplu.ro/".into();
        tree.world.now_ms = Some(now);
        tree.world.styled = true;
        tree.world.laid = true;
        tree.open("<style>@keyframes k { from { z-index: 0 } to { z-index: 100 } } #s { overflow: auto; width: 100px; height: 100px } #s > div { height: 50px } #t { animation: k linear both; animation-timeline: view() } #u { animation: k linear both; animation-timeline: scroll() }</style>
            <div id=s><div></div><div id=u></div><div id=t></div><div id=v></div><div></div><div></div><div></div><div></div></div><script>
            const z = (e) => getComputedStyle(e).zIndex, a = v.animate({ zIndex: [0, 10] }, { timeline: new ScrollTimeline({ source: s }), fill: 'both' });
            const say = () => console.log(s.scrollTop, z(t), z(u), z(v), String(a.currentTime)); say();
            (async () => { for (const y of [75, 300]) { s.scrollTop = y; await new Promise((r) => setTimeout(r, 50)); say(); } console.log(CSS.supports('animation-timeline: scroll()'), a.playState, new ViewTimeline({ subject: t }).startOffset.toString()); })();</script>");
        let mut p = Page::new(tree, Limits { max_steps: 20_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["0 0 0 auto null", "75 50 25 3 25%", "300 100 100 10 100%", "true finished 0px"]);
        for _ in 0..50 {
            if p.next_timer().is_none() {
                return;
            }
            pass(20);
            p.run_timer();
        }
        panic!("something still runs");
    });
}

/// The corners of a turned box (`getBoxQuads`), points carried from one box to another, pseudo-elements as objects.
#[test]
fn corners_of_boxes() {
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "http://exemplu.ro/".into();
        tree.world.now_ms = Some(now);
        tree.world.styled = true;
        tree.world.laid = true;
        tree.open("<style>body { margin: 0 } #a { position: absolute; left: 10px; top: 20px; width: 100px; height: 50px; transform: rotate(90deg) } #b { position: absolute; left: 200px; top: 0; width: 40px; height: 40px; border: 5px solid; margin: 3px }</style>
            <div id=a></div><div id=b></div><script>
            const r = (v) => Math.round(v * 1000) / 1000, q = (x) => [x.p1, x.p2, x.p3, x.p4].map((p) => `${r(p.x)},${r(p.y)}`).join(' ');
            console.log(a.offsetWidth, a.getBoundingClientRect().width, q(a.getBoxQuads()[0]));
            console.log(q(b.getBoxQuads({ box: 'margin' })[0]), q(b.getBoxQuads({ box: 'content', relativeTo: b })[0]));
            const p = b.convertPointFromNode({ x: 0, y: 0 }, a), back = a.convertPointFromNode(p, b);
            console.log(r(p.x), r(p.y), r(back.x), r(back.y));
            const before = b.pseudo('::BEFORE');
            console.log(before === b.pseudo('::before'), before.type, before.parent === b, before.pseudo('::marker').selectorText, b.pseudo('::first-line'), before.getBoxQuads().length);
            const vt = document.documentElement.pseudo('::view-transition-new(x)');
            console.log(vt.parent.parent.selectorText, vt.parent.parent.parent.type, 'pseudoTarget' in new MouseEvent('click'));
            try { b.convertPointFromNode({ x: 0, y: 0 }, document.createElement('div')); } catch (e) { console.log(e.name); }
            const c = document.createElement('div'), d = c.appendChild(document.createElement('div'));
            c.style.cssText = 'position: absolute; top: 100px; left: 7px'; d.style.cssText = 'margin-top: 9px; height: 5px'; document.body.append(c);
            const was = [d.offsetTop, d.offsetLeft, c.offsetTop]; c.style.transform = 'translate(40px, 30px) rotate(10deg)'; d.style.translate = '3px 4px';
            console.log(was.join(), [d.offsetTop, d.offsetLeft, c.offsetTop].join(), Math.round(d.getBoundingClientRect().top) !== was[0] + 100);</script>");
        let mut p = Page::new(tree, Limits { max_steps: 20_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), [
            "100 50 85,-5 85,95 35,95 35,-5",
            "200,0 256,0 256,56 200,56 5,5 45,5 45,45 5,45",
            "-118 -8 0 0",
            "true ::before true ::marker null 0",
            "::view-transition-group(x) ::view-transition true",
            "NotFoundError",
            "9,0,100 9,0,100 true",
        ]);
    });
}

/// A clock that goes on by itself, a little at every look: loops that wait for a moment end.
fn ticking() -> f64 {
    pass_a_little();
    now()
}
fn pass_a_little() {
    TICKS.with(|t| {
        t.set(t.get() + 1);
        if t.get() % 10 == 0 {
            pass(1);
        }
    });
}
thread_local!(static TICKS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });

/// What took long (`long-animation-frame`, `longtask`): which script, called by whom, written where. And after a `ResizeObserver` the
/// promise jobs still wait for the end of the script.
#[test]
fn what_takes_long() {
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "http://exemplu.ro/".into();
        tree.world.now_ms = Some(ticking);
        tree.world.styled = true;
        tree.world.laid = true;
        tree.open("<body><p id=a style='width: 10px'>x</p><script>
const busy = (ms) => { const to = performance.now() + ms; while (performance.now() < to); };
let seen = 0;
new PerformanceObserver((l) => { for (const e of l.getEntries()) {
  if (e.entryType === 'longtask') { console.log('task', e.name, e.attribution[0].containerType, e.duration >= 80); continue; }
  console.log('frame', e.duration >= 80, e.renderStart > 0, e.blockingDuration > 25, e.scripts.map((s) => [s.invokerType, s.invoker, s.sourceFunctionName, s.sourceLine, s.windowAttribution, s.window === window].join(' ')).join());
} }).observe({ entryTypes: ['longtask', 'long-animation-frame'] });
setTimeout(function heavy() { busy(90); }, 200);
setTimeout(() => requestAnimationFrame(function drawn() { a.style.width = '20px'; busy(90); }), 1000);
setTimeout(() => {
  new ResizeObserver((l, o) => { o.disconnect(); setTimeout(() => {
    const out = [];
    a.onclick = () => { Promise.resolve().then(() => out.push('job')); a.dispatchEvent(new Event('x')); out.push('after'); };
    a.click(); out.push('end'); setTimeout(() => console.log(out.join()));
  }, 50); }).observe(a);
}, 2000);
</script>");
        let mut p = Page::new(tree, Limits { max_steps: 200_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        p.painted(true);
        for _ in 0..3000 {
            pass(4);
            p.run_timer();
        }
        let mut l = lines(&mut p);
        l.sort();
        assert_eq!(l, [
            "after,end,job",
            "frame true false true user-callback TimerHandler:setTimeout heavy 8 self true",
            "frame true true true user-callback FrameRequestCallback drawn 9 self true",
            "task self window true",
            "task self window true",
        ]);
    });
}

/// What is selected: without what cannot be selected, over pieces that cannot be written in, across shadow trees, in a field that has lost
/// the focus.
#[test]
fn chosen_around_corners() {
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "http://exemplu.ro/".into();
        tree.world.now_ms = Some(now);
        tree.world.styled = true;
        tree.world.laid = true;
        tree.open("<body><div id=c><span style='user-select: none'>1 <b>x</b></span>cod</div><div id=h contenteditable>ab<span contenteditable=false>Ana</span>cd  <i> ef</i></div><div contenteditable id=o><div contenteditable=false><div id=n contenteditable>in</div></div></div><input id=f value='un text'><button id=b>b</button><div id=g></div><p id=p>dupa</p><script>
            const s = getSelection(), at = () => `${s.focusNode.data ?? s.focusNode.id} ${s.focusOffset}`, step = (d, n) => { const l = []; while (n--) { s.modify('move', d, 'character'); l.push(at()); } return l.join(', '); };
            s.selectAllChildren(c); console.log(`${s}`);
            s.collapse(h.firstChild, 2); console.log(document.activeElement.id, step('forward', 3), '|', step('backward', 2));
            s.collapse(h.childNodes[2], 2); console.log(step('forward', 2), '|', step('backward', 2));
            s.collapse(n.firstChild, 1); console.log(document.activeElement.id);
            f.select(); console.log(document.activeElement.id, `${s}`); b.focus(); console.log(document.activeElement.id, `${s}`); s.removeAllRanges(); console.log(`${s}` === '');
            const r = g.attachShadow({ mode: 'open' }); r.innerHTML = '<p>umbra</p>'; const t = r.firstChild.firstChild;
            s.setBaseAndExtent(p.firstChild, 2, t, 1); let q = s.getComposedRanges({ shadowRoots: [r] })[0];
            console.log(s.isCollapsed, s.direction, q.startContainer === t, q.startOffset, q.endContainer === p.firstChild, q.endOffset);
            g.remove(); q = s.getComposedRanges({ shadowRoots: [r] })[0]; console.log(q.startContainer === document.body, s.rangeCount);</script>");
        let mut p = Page::new(tree, Limits { max_steps: 20_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), [
            "cod",
            "h cd   0, cd   1, cd   2 | cd   1, cd   0",
            "cd   3,  ef 2 |  ef 1, cd   2",
            "n",
            "f un text",
            "b un text",
            "true",
            "true backward true 1 true 2",
            "true 1",
        ]);
    });
}

/// What is asked for: the poster of a film made by a script; not an address that has swallowed a piece of the page, nor one with a name and
/// a password; whose cookies go is said.
#[test]
fn what_is_asked_for() {
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/".into();
        tree.world.now_ms = Some(now);
        tree.world.all = true;
        tree.open("<body><script>
            const v = document.createElement('video'); v.setAttribute('poster', '/afis.png'); document.body.append(v);
            for (const u of ['/a.png?x=\\n<b', '/b.png?<', 'https://ana:parola@alt.ro/c.png', 'https://alt.ro/d.png']) { const i = new Image(); i.onerror = () => console.log('nu', u.slice(1, 6)); i.src = u; }
            fetch('/e\\n?<').catch(() => console.log('nu e'));
            const r = new Response('x', { headers: [['Content-Type', 'text/html'], ['Content-Type', 'text/plain']] }); r.blob().then((b) => console.log(b.type));
        </script>");
        let mut p = Page::new(tree, Limits { max_steps: 20_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        let mut l = lines(&mut p);
        l.sort();
        assert_eq!(l, ["nu a.png", "nu e", "nu ttps:", "text/plain"]);
        let mut asked: Vec<String> = p.page().world.requests.iter().map(|r| format!("{} {}", r.url, r.headers.iter().find(|h| h.0 == "Sec-Fetch-Storage-Access").map_or("-", |h| &h.1))).collect();
        asked.sort();
        assert_eq!(asked, ["https://alt.ro/d.png active", "https://exemplu.ro/afis.png -", "https://exemplu.ro/b.png?%3C -"]);
    });
}

/// A script that runs for too long is stopped, and nothing else: its own `catch` and `finally` do not keep it alive, the other
/// listeners hear the event, promise jobs still wait for the end of the script that made them.
#[test]
fn a_script_that_never_ends() {
    run(|| {
        let mut p = open(
            "<p id=p></p><script>addEventListener('error', (e) => console.log('eroare', e.message));\
            p.addEventListener('x', () => { try { for (;;); } catch { console.log('nu') } finally { console.log('nici asta') } });\
            p.addEventListener('x', () => console.log('al doilea'));\
            p.dispatchEvent(new Event('x')); Promise.resolve().then(() => console.log('promisiune')); console.log('mai departe', event);</script>\
            <script>Promise.resolve().then(() => console.log('p2')); p.dispatchEvent(new Event('y')); p.addEventListener('y', () => 0); p.dispatchEvent(new Event('y')); console.log('s2')</script>\
            <script>setTimeout(() => { for (;;); }); setTimeout(() => { Promise.resolve().then(() => console.log('p3')); p.dispatchEvent(new Event('y')); console.log('t3') }, 5);\
            async function f() { for (;;); } setTimeout(() => { f().then(0, (e) => console.log('respinsa', e.message)); console.log('t4') }, 9);</script>",
        );
        assert_eq!(lines(&mut p), ["eroare Uncaught Error: the script ran for too long", "Uncaught Error: the script ran for too long", "al doilea", "mai departe undefined", "promisiune", "s2", "p2",
            "eroare Uncaught Error: the script ran for too long", "Uncaught Error: the script ran for too long", "t3", "p3", "t4", "respinsa the script ran for too long"]);
        // The second time in one task everything stops; the next task finds the page as it was.
        let mut p = open(
            "<p id=p></p><script>p.addEventListener('x', () => { for (;;); }); p.addEventListener('x', () => { for (;;); }); p.addEventListener('x', () => console.log('nu'));\
            p.addEventListener('y', () => 0); setTimeout(() => { Promise.resolve().then(() => console.log('p')); p.dispatchEvent(new Event('y')); console.log('t', event) }); p.dispatchEvent(new Event('x'));</script>",
        );
        let l = lines(&mut p);
        assert_eq!(l[l.len() - 2..], ["t undefined", "p"], "{l:?}");
    });
}

/// A script of the browser's window is a script like the others: the promise jobs wait for its end.
#[test]
fn a_script_of_the_window_is_one() {
    run(|| {
        let mut p = open("<p id=p></p>");
        p.run_script("p.addEventListener('x', () => console.log('x')); Promise.resolve().then(() => console.log('p')); p.dispatchEvent(new Event('x')); console.log('s')", "").unwrap();
        assert_eq!(lines(&mut p), ["x", "s", "p"]);
    });
}

/// `<template for>`: its content goes to the place marked before, while it is still being read, and the marks go away at its end.
#[test]
fn content_that_comes_later_finds_its_place() {
    run(|| {
        let mut p = open(
            r#"<div id=a><?start name="p"?><b>asteapta</b><?end?></div><p id=b>1 <?marker name="q"?> 3</p><svg><?marker name="s"?></svg>
            <template for=p><i>gata<script>console.log(a.querySelector('b') === null, document.querySelector('template') === null)</script></i></template>
            <script>console.log(a.childNodes.length, a.firstChild.localName)</script><template for=q>2</template><template for=nimic>x</template><template for=s>y</template>
            <script>console.log(b.textContent, b.childNodes.length, document.querySelectorAll('template').length)</script>
            <script>const d = document.createElement('div'); d.innerHTML = '<u><?start name="z"?>vechi</u><template for=z>nou</template>'; console.log(d.innerHTML)</script>"#,
        );
        assert_eq!(lines(&mut p), ["true true", "1 i", "1 2 3 2 2", "<u>nou</u>"]);
    });
}

/// The attributes written in a processing instruction; the numbers of the frames belong to the window, and so does its prototype.
#[test]
fn instructions_and_the_window_itself() {
    run(|| {
        let mut p = open(
            r#"<iframe name=n></iframe><script>const x = document.createProcessingInstruction('t', 'a="1" b="&lt;"');
            x.setAttribute('c', '"'); x.removeAttribute('a'); console.log(x.data, x.getAttribute('b'), x.getAttributeNames().join()); x.data = 'a=1'; console.log(x.hasAttributes());
            const no = (f) => { try { f(); return false } catch (e) { return e.name } };
            console.log(no(() => { 'use strict'; Object.defineProperty(window, 0, { value: 1 }) }), no(() => Object.setPrototypeOf(window, {})), no(() => Object.preventExtensions(window)), delete window[0], delete window[1], window[0] === frames.n);
            const f = window[0]; document.querySelector('iframe').remove(); console.log(f.parent, f.top, 0 in window)</script>"#,
        );
        assert_eq!(lines(&mut p), [r#"b="&lt;" c="&quot;" < b,c"#, "false", "TypeError TypeError TypeError false true true", "null null false"]);
    });
}

/// `list[i]` and `list.length` answer at once, and still see every change of the tree and what scripts put in front of them.
#[test]
fn lists_read_in_a_loop() {
    run(|| {
        let mut p = open(
            "<ul id=u><li>a<li>b</ul><script>const live = u.children, all = u.querySelectorAll('li'), t = (l) => { let s = l.length + ':'; for (let i = 0; i < l.length; i++) s += l[i].textContent; return s + l[9] };\
            console.log(t(live), t(all)); u.append(document.createElement('li')); u.lastChild.textContent = 'c'; console.log(t(live), t(all)); u.firstChild.remove(); console.log(t(live), t(all));\
            Object.defineProperty(all, 'length', { value: 1 }); console.log(t(all)); Object.defineProperty(HTMLCollection.prototype, 'length', { get() { return 0 } }); console.log(live.length)</script>",
        );
        assert_eq!(lines(&mut p), ["2:abundefined 2:abundefined", "3:abcundefined 2:abundefined", "2:bcundefined 2:abundefined", "1:aundefined", "0"]);
    });
}

/// A custom element that is defined before the parser comes to it: its class runs first, then its attributes come, then it goes into the
/// page, then what is inside it. One whose class fails is an unknown element; what the class returns takes the place of the element.
#[test]
fn custom_elements_made_by_the_parser() {
    run(|| {
        let mut p = open(
            r#"<script>class A extends HTMLElement { static observedAttributes = ['x']; constructor() { super(); console.log('made', this.attributes.length, this.parentNode, document.querySelectorAll('b').length) }
            attributeChangedCallback(n, a, b) { console.log(n, a, b, this.isConnected) } connectedCallback() { console.log('in', this.childNodes.length, this.getAttribute('y')) } }
            customElements.define('a-a', A); customElements.define('a-b', class extends HTMLElement { constructor() { super(); this.append('x') } });
            customElements.define('a-p', class extends HTMLParagraphElement { connectedCallback() { console.log('p', this.childNodes.length) } }, { extends: 'p' });</script>
            <b></b><a-a x=1 y=2>text<i>i</i></a-a><b></b><a-b>z</a-b><p is=a-p>q</p>
            <script>const e = document.querySelector('a-a'), f = document.querySelector('a-b'); console.log(e.textContent, e.nextSibling.localName, f instanceof HTMLUnknownElement, f.textContent);
            document.write('<a-a>w</a-a>'); console.log(document.body.lastChild.textContent)</script>"#,
        );
        assert_eq!(lines(&mut p), ["made 0 null 1", "x null 1 false", "in 0 2", "Uncaught NotSupportedError: The new element is not empty", "p 0", "texti b true z", "made 0 null 2", "in 0 null", "w"]);
    });
}

/// `history.back()` twice goes two steps back; what the page does meanwhile does not change where it goes; the place in the page and
/// `scrollRestoration` belong to each entry; too many changes are not done.
#[test]
fn history_steps_one_after_another() {
    run(|| {
        let mut p = open(
            r##"<script>onload = () => setTimeout(async () => { const wait = () => new Promise((r) => addEventListener('popstate', r, { once: true }));
            for (const h of ['#1', '#2', '#3']) history.pushState(h, '', h); history.scrollRestoration = 'manual';
            history.back(); history.back(); await wait(); console.log(location.hash, history.scrollRestoration); await wait(); console.log(location.hash);
            history.forward(); location.hash = '#nou'; await new Promise((r) => setTimeout(r, 5)); console.log(location.hash, history.length);
            let n = 0; for (let i = 0; i < 300; i++) { history.replaceState(i, ''); if (history.state === i) n++ } console.log(n < 201) }, 0)</script>"##,
        );
        assert_eq!(lines(&mut p), ["#2 auto", "#1", "#nou 3", "the page goes somewhere too often: what is more than 200 times in 10 seconds is not done", "true"]);
    });
}

/// `<a name>` is a place to go to; `window.stop()` ends the reading of the page, without `load`.
#[test]
fn places_and_stops() {
    run(|| {
        let mut p = open("<a name='loc'>x</a><script>location.hash = '#loc'; console.log(document.querySelector(':target').name)</script>");
        assert_eq!(lines(&mut p), ["loc"]);
        let mut p = open(
            "<script>onload = () => console.log('load'); document.onreadystatechange = () => console.log(document.readyState); addEventListener('DOMContentLoaded', () => console.log('dcl'))</script>\
            <script>stop(); setTimeout(() => console.log(document.querySelector('u')), 5)</script><u>x</u>",
        );
        assert_eq!(lines(&mut p), ["interactive", "complete", "null"]);
    });
}

/// A range on the text of a field moves with the edits, forgets the field when it leaves the page, and says where it is.
#[test]
fn ranges_on_field_text() {
    run(|| {
        let mut p = open(
            "<input id=i value=ABCDE><textarea id=t>Hello\nWorld</textarea><script>
            const i = document.getElementById('i'), r = i.createValueRange(1, 4);
            i.setRangeText('Q', 0, 0); console.log(r.startOffset, r.endOffset, r instanceof AbstractRange, r instanceof Range, r.startContainer);
            i.value = i.value; console.log(r.startOffset, r.endOffset);
            i.value = 'xy'; console.log(r.startOffset, r.endOffset, r.collapsed);
            const t = document.getElementById('t'), a = t.createValueRange(3, 8), b = t.createValueRange(9, 9);
            console.log(a.getClientRects().length, b.getClientRects().length, b.getBoundingClientRect().width);
            try { t.createValueRange(0, 99) } catch (e) { console.log(e.name) }
            try { document.createElement('input').createValueRange.call(document.body, 0, 0) } catch (e) { console.log(e.name) }
            i.type = 'checkbox'; try { i.createValueRange(0, 0) } catch (e) { console.log(e.name) }
            t.remove(); console.log(a.startOffset, a.endOffset); a.disconnect();</script>",
        );
        // (This tree is not laid out: no boxes; WPT `dom/ranges/tentative` checks them with the layout.)
        assert_eq!(lines(&mut p), ["2 5 true false undefined", "2 5", "0 0 true", "0 0 0", "IndexSizeError", "TypeError", "NotSupportedError", "0 0"]);
    });
}

/// `<template shadowrootadoptedstylesheets>` (CSS modules named through the import map) and the wheel: its transaction and the box it scrolls.
#[test]
fn declared_sheets_and_the_wheel() {
    run(|| {
        let mut p = open("<script type=importmap>{ \"imports\": { \"blue\": \"data:text/css,b { color: blue }\" } }</script>\
            <div id=h><template shadowrootmode=open shadowrootserializable shadowrootadoptedstylesheets='blue blue nowhere'><b>x</b></template></div>\
            <script>const r = document.getElementById('h').shadowRoot; console.log(r.adoptedStyleSheets.length, r.adoptedStyleSheets[0].cssRules[0].cssText);\
            console.log(document.getElementById('h').getHTML({ serializableShadowRoots: true }).includes('shadowrootadoptedstylesheets=\"blue blue nowhere\"'), document.createElement('template').shadowRootAdoptedStyleSheets === '');\
            const c = document.getElementById('h').cloneNode(true); console.log(c.shadowRoot === null);\
            const e1 = new Event('a'), e2 = new Event('b'); console.log(Math.round(e1.timeStamp * 1000) % 5, Math.round(e2.timeStamp * 1000) % 5);</script>");
        assert_eq!(lines(&mut p), ["1 b { color: blue; }", "true true", "true", "0 0"]);
        // (Nothing is laid out here: the wheel only goes to its target, and nothing breaks.)
        let h = by_id(&p, "h");
        assert!(p.wheel(Some(h), 5.0, 5.0, 0.0, 30.0));
        p.wheel_scroll(Some(h), 0.0, 30.0);
        p.wheel_scroll(None, 0.0, -30.0);
        assert!(lines(&mut p).is_empty());
    });
}

/// ORB: without CORS, a page of another site gets scripts, sheets and pictures, never its data.
#[test]
fn opaque_answers_that_are_blocked() {
    run(|| {
        let (l, _) = open_net(&[], "<script>const g = (u) => fetch(u, { mode: 'no-cors' }).then((r) => r.type, (e) => e.name);\
            (async () => { console.log(await g('https://alt.ro/date.json'), await g('https://alt.ro/s.js'), await g('https://alt.ro/text'), await g('https://alt.ro/pdf'), await g('https://alt.ro/lipsa')) })()</script>", |r: &Request| {
            Some(match r.url.as_str() {
                "https://alt.ro/date.json" => (vec![("Content-Type", "application/json")], "{\"a\": 1}"),
                "https://alt.ro/s.js" => (vec![("Content-Type", "application/json")], "var a = 1; a++;"),
                "https://alt.ro/text" => (vec![("Content-Type", "text/plain")], "hello, world!"),
                "https://alt.ro/pdf" => (vec![("Content-Type", "application/pdf")], "%PDF-1.4"),
                "https://alt.ro/lipsa" => (vec![], "{}"),
                _ => return None,
            })
        });
        assert_eq!(l, ["TypeError opaque TypeError TypeError opaque"]);
    });
}

/// CSS Gaps 1: the rules in gaps as lists, with repeats; read, written back, computed and moved.
#[test]
fn lists_of_rules_in_gaps() {
    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/pagina.html".into();
    tree.world.now_ms = Some(now);
    tree.world.styled = true;
    tree.open("<div id=d></div><script>\
        const t = (p, v) => { d.style.cssText = ''; d.style.setProperty(p, v); return d.style.getPropertyValue(p); };\
        console.log(t('row-rule-width', 'repeat(2, thin, 10px), 5px'), '|', t('column-rule-color', 'red, repeat(auto, blue)'), '|', t('row-rule-width', 'repeat(auto, 1px), repeat(auto, 2px)'), '|', t('row-rule-width', 'repeat(0, 1px)'), '|', t('column-rule-width', '10px,,20px'));\
        console.log(t('rule', 'repeat(2, 5px solid red), dotted'), '|', d.style.rowRuleStyle, '|', t('rule-width', '1px, 2px'), d.style.columnRuleWidth);\
        d.style.cssText = 'column-rule-style: solid; column-rule-color: red, blue'; console.log(getComputedStyle(d).columnRuleColor);\
        d.style.cssText = 'column-rule-style: solid; column-rule-width: repeat(auto, 10px, 20px)';\
        const a = d.animate([{ columnRuleWidth: 'repeat(auto, 30px)' }, { columnRuleWidth: 'repeat(auto, 50px)' }], { duration: 1000, composite: 'accumulate' }); a.pause(); a.currentTime = 500;\
        console.log(getComputedStyle(d).columnRuleWidth); a.cancel();\
        const b = d.animate([{ columnRuleWidth: 'repeat(2, 10px)' }, { columnRuleWidth: '25px' }], 1000); b.pause(); b.currentTime = 500; console.log(getComputedStyle(d).columnRuleWidth);</script>");
    let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
    p.load();
    assert_eq!(
        lines(&mut p),
        [
            "repeat(2, thin, 10px), 5px | red, repeat(auto, blue) |  |  | ",
            "repeat(2, 5px solid red), dotted | repeat(2, solid), dotted | 1px, 2px 1px, 2px",
            "rgb(255, 0, 0), rgb(0, 0, 255)",
            "repeat(auto, 50px, 60px)",
            "17px, 17px",
        ]
    );
    // (Where the rules stop, and the shorthands of both gaps.)
    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/pagina.html".into();
    tree.world.styled = true;
    tree.open("<div id=d></div><script>        const t = (p, v, q = p) => { d.style.cssText = ''; d.style.setProperty(p, v); return d.style.getPropertyValue(q); };        console.log(t('rule-inset', '10px 20px'), '|', t('column-rule-inset', '10px / 20px', 'column-rule-inset-junction'), '|', t('row-rule-inset', 'overlap-join 10px 20px'), '|', t('rule-inset-start', 'overlap-join', 'row-rule-inset-junction-start'), '|', t('rule-break', 'intersection', 'rule-break'));        d.style.cssText = 'rule-inset: 5% 10% / 15%; rule-visibility-items: around'; const s = getComputedStyle(d); console.log(s.rowRuleInset, '|', s.ruleInsetEnd, '|', s.columnRuleInsetJunctionStart, '|', s.ruleVisibilityItems);</script>");
    let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
    p.load();
    assert_eq!(lines(&mut p), ["10px 20px / 10px 20px | 20px |  | overlap-join | intersection", "5% 10% / 15% 15% |  | 15% | around"]);
}

/// The prelude is read on skips (its function bodies at their first call): reading them later gives the same
/// tree as reading it at once, and the skipping really leaves most of it out (24 Dec 2026).
#[test]
fn prelude_read_on_skips() {
    let (whole, skipped) = cyber_js::parser::check_lazy_reading(&cyber_pagina::prelude(), Limits::default().max_nesting).expect("the same tree");
    assert!(skipped * 3 < whole, "skipped {skipped} of {whole}");
}

#[test]
fn corner_shapes() {
    // CSS Borders 4: `corner-*-shape` and the shorthands of the corners, read and written back.
    run(|| {
        let mut p = open(
            "<div id=d></div><script>
            const d = document.getElementById('d'), s = d.style;
            s.corner = '10px 20px / 5px bevel'; console.log(s.corner, s.cornerTopRightShape, s.borderTopRightRadius);
            s.cssText = 'corner-top: round 10% / 2rem'; console.log(s.cornerTop, s.cornerTopLeftShape);
            s.cssText = 'corner-shape: superellipse(.5) scoop superellipse(.5) scoop'; console.log(s.cornerShape, s.cornerBottomLeftShape);
            s.cssText = 'corner-top-left: 10px / 5px notch'; console.log(s.cornerTopLeft, s.borderTopLeftRadius);
            s.cssText = 'border-left-radius: 1px 2% / 3px'; console.log(s.borderLeftRadius, s.borderBottomLeftRadius);
            s.cssText = ''; for (const v of ['auto', 'round 10px round', 'superellipse(1 2)', '10px / bevel']) { s.corner = v; s.cornerShape = v; } console.log(s.cssText === '');</script>",
        );
        assert_eq!(
            lines(&mut p),
            [
                "bevel 10px 20px / 5px bevel 20px 5px",
                "10% / 2rem round",
                "superellipse(0.5) scoop scoop",
                "notch 10px 5px 10px 5px",
                "1px 2% / 3px 2% 3px",
                "true"
            ]
        );
    });
}

#[test]
fn logical_sides() {
    // CSS Logical 1: the logical longhands are the physical ones of the writing mode and the direction; the later one wins.
    // CSS Borders 4: a width is kept as a length, but `getComputedStyle` gives 0 where the border is not drawn.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>.a { margin-left: 1px; margin-inline-start: 5px } .b { margin-inline-start: 5px; margin-left: 1px }</style>
            <div id=a class=a></div><div id=b class=b></div>
            <div id=c style='direction: rtl; margin-inline-start: 7px; writing-mode: vertical-rl; border-block-start: 3px solid red'></div>
            <div id=e style='border-top: 5px none'><div id=f style='border-top-style: solid; border-top-width: inherit'></div></div>
            <script>
            const c = (id, k) => getComputedStyle(document.getElementById(id)).getPropertyValue(k);
            console.log(c('a', 'margin-left'), c('b', 'margin-left'), c('a', 'margin-inline-start'));
            console.log(c('c', 'margin-bottom'), c('c', 'margin-left'), c('c', 'border-right-width'), c('c', 'border-top-width'));
            console.log(c('e', 'border-top-width'), c('f', 'border-top-width'));
            document.getElementById('f').style.borderTopWidth = 'hairline'; console.log(c('f', 'border-top-width'));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["5px 1px 5px", "7px 0px 3px 0px", "0px 5px", "1px"]);
    });
}

#[test]
fn shadow_parts() {
    // CSS Borders 4 (proposals): the parts of `box-shadow` as lists, `border-clip`, `border-shape` with its boxes.
    run(|| {
        let mut p = styled(
            "<div id=t></div><script>
            const s = t.style, c = getComputedStyle(t), out = [];
            for (const [k, v] of [['box-shadow-offset', '0 0'], ['box-shadow-offset', '10px 10px, 1px 2px'], ['box-shadow-color', 'red, blue'], ['box-shadow-blur', '-1px'], ['border-clip', '0 1fr'], ['border-shape', 'circle() border-box circle() content-box'], ['border-shape', 'padding-box circle()']]) { s.cssText = ''; s.setProperty(k, v); out.push(s.getPropertyValue(k) + ' / ' + c.getPropertyValue(k)); }
            console.log(out.join(' | '));</script>",
        );
        assert_eq!(
            lines(&mut p),
            ["0 0 / 0px | 10px 10px, 1px 2px / 10px, 1px 2px | rgb(255, 0, 0), rgb(0, 0, 255) / rgb(255, 0, 0), rgb(0, 0, 255) |  / 0px | 0 1fr / 0 1fr | circle() circle() content-box / circle() circle() content-box |  / none"]
        );
    });
}

#[test]
fn tree_counting() {
    // CSS Values 5: `sibling-index()` and `sibling-count()` are numbers in the computed value, also in a box and in a
    // keyframe; one with something inside is no value, and a descriptor takes none.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>#t { width: calc(10px * sibling-index()); z-index: sibling-count(); height: 5px }
            @keyframes k { from { top: calc(100px * sibling-index()) } to { top: 0px } }
            #m { animation: k 1000s step-end; position: absolute }
            @page { margin: 9px; margin: calc(1px * sibling-index()) }</style>
            <div><p></p><p id=rm></p><div id=t></div><b id=m></b></div>
            <script>
            const t = document.getElementById('t'), s = getComputedStyle(t), e = document.createElement('div');
            console.log(s.width, s.zIndex, t.offsetWidth, getComputedStyle(document.getElementById('m')).top);
            e.style.left = 'calc(1px * sibling-index(2))'; e.style.zIndex = 'calc(sibling-index())'; e.style.rotate = 'calc(sibling-index() * 2rad * pi)';
            console.log(JSON.stringify(e.style.left), e.style.zIndex, e.style.rotate, document.styleSheets[0].cssRules[3].style.margin);
            document.getElementById('rm').remove();
            console.log(s.width, s.zIndex, t.offsetWidth, getComputedStyle(document.getElementById('m')).top);</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["30px 4 30 400px", "\"\" sibling-index() calc(360deg * sibling-index()) 9px", "20px 3 20 300px"]);
    });
}

#[test]
fn variables_later() {
    // CSS Variables 1–2: a shorthand with `var()` is taken apart when its variables are known; a cycle makes its custom
    // properties invalid (no fallback for them); `revert-layer` left by the variables rolls back (to the layer below: in the
    // same layer, `aa` does not count, CSS Cascade 5); `{}` around a fallback.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>#a { --m: 3px 5px 7px 11px; margin: var(--m) }
            #b { --x: var(--y, z); --y: var(--x); --w: var(--x, ok); --e: ; color: var(--no, {rgb(1, 2, 3)}) }
            #c { --e: ; --q: aa; --q: var(--e) revert-layer; --n: 20; width: calc(var(--n)px + 1px) }</style>
            <div id=a></div><div id=b></div><div id=c></div>
            <script>
            const c = (id) => getComputedStyle(document.getElementById(id));
            console.log(c('a').marginLeft, c('a').marginTop, c('a').marginBottom);
            console.log(JSON.stringify([c('b').getPropertyValue('--x'), c('b').getPropertyValue('--y'), c('b').getPropertyValue('--w')]), c('b').color);
            console.log(c('c').getPropertyValue('--q'));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["11px 3px 7px", "[\"\",\"\",\"ok\"] rgb(1, 2, 3)", ""]);
    });
}

#[test]
fn flow_keywords() {
    // CSS Writing Modes 4: the values of SVG 1.1 as the new ones, `sideways-right` as `sideways`, `digits` with 2 to 4;
    // what is not of the grammar is no declaration; `text-orientation` and `text-combine-upright` are inherited.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>#a { writing-mode: tb-rl; writing-mode: foo; text-orientation: sideways-right; text-combine-upright: digits }
            #b { text-combine-upright: digits calc(2 + 1) } #c { text-combine-upright: digits calc(3 * 1.0) }</style>
            <div id=a><span id=s></span></div><div id=b></div><div id=c></div>
            <script>
            const c = (id) => getComputedStyle(document.getElementById(id));
            console.log(c('a').writingMode, c('a').textOrientation, c('a').textCombineUpright, c('s').textOrientation, c('s').textCombineUpright);
            console.log(c('b').textCombineUpright, c('c').textCombineUpright);</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["vertical-rl sideways digits 2 sideways digits 2", "digits 3 none"]);
    });
}

#[test]
fn at_property() {
    // CSS Properties and Values API 1: `@property` from a sheet — a wrong `syntax` is `*`, a wrong `initial-value` drops the
    // rule; `inherits: false` is not inherited and starts with its initial value, as computed; a script's registration wins.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>@property --a { syntax: '<length>'; inherits: false; initial-value: 4px }
            @property --c { syntax: '<color>'; inherits: true; initial-value: green }
            @property --d { syntax: '<angle>'; inherits: false; initial-value: 1turn }
            @property --bad { syntax: '<length>'; inherits: false; initial-value: 3em }
            @property --s { syntax: <length>; inherits: maybe; initial-value: x }
            #o { --a: 9px; --c: blue; --bad: 1px } #i { width: var(--a) }</style>
            <div id=o><div id=i></div></div>
            <script>
            const c = (id, k) => getComputedStyle(document.getElementById(id)).getPropertyValue(k);
            const r = document.styleSheets[0].cssRules;
            console.log(r.length, r[3].syntax, r[3].inherits, r[3].initialValue);
            console.log(c('o', '--a'), c('i', '--a'), c('i', 'width'), c('i', '--c'), c('i', '--d'), c('i', '--bad'));
            CSS.registerProperty({ name: '--d', syntax: '<time>', inherits: false, initialValue: '1000ms' });
            console.log(c('i', '--d'));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["6 * true x", "9px 4px 4px rgb(0, 0, 255) 360deg 1px", "1s"]);
    });
}

#[test]
fn registered_computed() {
    // CSS Properties and Values API 1, 2.4: a registered property as computed — `calc()` worked out, lengths in `px` (of the
    // letters; of the screen only in an initial value), integers rounded, `<transform-list>` with its numbers worked out.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>@property --v { syntax: '<length>'; inherits: false; initial-value: 10vw }
            #a { font-size: 10px; --l: calc(14em + 10px); --i: calc(2.6 + 3.1); --t: scale(calc(2 + 1)); --w: 13vw; --r: 1in }</style>
            <div id=a></div>
            <script>
            for (const [n, s] of [['--l', '<length>'], ['--i', '<integer>'], ['--t', '<transform-list>'], ['--w', '<length>'], ['--r', '<length>']]) CSS.registerProperty({ name: n, syntax: s, inherits: false, initialValue: s === '<transform-list>' ? 'scale(1)' : '0' });
            const c = getComputedStyle(document.getElementById('a'));
            console.log(['--l', '--i', '--t', '--w', '--r', '--v'].map((k) => c.getPropertyValue(k)).join(' | '));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["150px | 6 | scale(3) | 13vw | 96px | 102.4px"]);
    });
}

#[test]
fn registered_invalid() {
    // CSS Properties and Values API 1, 2.4 and 4: a `var()` that does not work in a registered property is `unset` (with `*`, the
    // guaranteed-invalid value); `inherits` and `initialValue` may be left out; a colour that is no colour is `unset`.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>#o { color: rgb(1, 1, 1); --l: 42px; --a: 42px } #i { --l: var(--nu); --a: var(--nu); --c: url(x); color: var(--c); --n: red; width: var(--n, 10px) }
            @property --x { syntax: '<length>'; inherits: false; initial-value: 0px }</style>
            <div id=o><div id=i></div></div>
            <script>
            CSS.registerProperty({ name: '--l', syntax: '<length>' });
            CSS.registerProperty({ name: '--a', syntax: '*', initialValue: '0px' });
            CSS.registerProperty({ name: '--n', syntax: '<length>', inherits: false });
            const c = getComputedStyle(document.getElementById('i'));
            console.log(JSON.stringify(['--l', '--a', 'color', 'width'].map((k) => c.getPropertyValue(k))), document.styleSheets[0].cssRules[2].cssText);</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["[\"42px\",\"\",\"rgb(1, 1, 1)\",\"10px\"] @property --x { syntax: \"<length>\"; inherits: false; initial-value: 0px; }"]);
    });
}

#[test]
fn container_queries() {
    // CSS Conditional 5, 7: `@container` read and written back (a wrong prelude drops the rule), answered by the nearest
    // container that fits the query (by name and `container-type`), with the size of its content box; `style()`; container units.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>#o { container: Mare / inline-size; width: 400px; --x: da }
            #m { container-type: size; width: 200px; height: 100px; padding: 10px }
            @container (width > 300px) { #a { color: green } }
            @container Mare (width > 300px) { #b { color: green } }
            @container (min-width: 300px) or (unknown) { #c { color: red } }
            @container style(--x: da) and (height: 100px) { #d { color: green } }
            @container nu-e (width) { #e { color: red } }
            @container screen and (width) { #f { color: red } }
            #g { margin-left: 10cqi; margin-top: 10cqb }</style>
            <div id=o><div id=m><span id=a></span><span id=b></span><span id=c></span><span id=d></span><span id=e></span><span id=g></span></div></div>
            <script>
            const c = (id, k) => getComputedStyle(document.getElementById(id)).getPropertyValue(k);
            const r = document.styleSheets[0].cssRules;
            console.log(r.length, r[2].conditionText, r[3].containerName, r[3].containerQuery, r[5].conditionText);
            console.log(c('a', 'color'), c('b', 'color'), c('c', 'color'), c('d', 'color'), c('e', 'color'), c('g', 'margin-left'), c('g', 'margin-top'), c('o', 'container-name'));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["8 (width > 300px) Mare (width > 300px) style(--x: da) and (height: 100px)", "rgb(0, 0, 0) rgb(0, 128, 0) rgb(0, 0, 0) rgb(0, 128, 0) rgb(0, 0, 0) 20px 10px Mare"]);
    });
}

#[test]
fn container_query_units() {
    // CSS Conditional 5, 7.6: in a query, `rem` … by the root's letters, `lh` by the container's line, `cq*` by the containers
    // above the one asked (else the window); `cqi` / `cqb` in the writing mode of the element; a pseudo-element's own element
    // may be its container.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>:root { font-size: 10px } .s { container-type: size } .i { container-type: inline-size }
            #p { width: 300px; height: 80px } #c { width: 30px; height: 30px; line-height: 3px }
            @container (width = 3rem) { #a { color: green } }
            @container (width = 10cqw) { #b { color: green } }
            @container (width = 10lh) { #d { color: green } }
            #e { margin-left: 10cqi; margin-top: 10cqb; writing-mode: vertical-rl }
            #c::before { content: 'x'; font-size: 10cqw }</style>
            <div id=p class=i><div id=c class=s><span id=a></span><span id=b></span><span id=d></span><span id=e></span></div></div>
            <script>
            const c = (id, k, x) => getComputedStyle(document.getElementById(id), x).getPropertyValue(k);
            console.log(c('a', 'color'), c('b', 'color'), c('d', 'color'), c('e', 'margin-left'), c('e', 'margin-top'), c('c', 'font-size', '::before'));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["rgb(0, 128, 0) rgb(0, 128, 0) rgb(0, 128, 0) 3px 3px 3px"]);
    });
}

#[test]
fn container_style_registered() {
    // CSS Conditional 5, 7.4: `style()` with a registered property compares computed values (`0.5em` = `10px` with letters of
    // 20px, `initial` = the initial value, `style(--x)` = not the initial value); an unregistered one compares the text as it
    // is; `var()` in a size feature is worked out on the container.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>@property --l { syntax: '<length>'; inherits: false; initial-value: 10px }
            #o { font-size: 20px; container-type: inline-size; width: 200px; --w: 100px } #m { --l: 0.5em; --s: a  b }
            @container style(--l: 10px) { #a { color: green } }
            @container style(--l: initial) { #b { color: green } }
            @container not style(--l) { #c { color: green } }
            @container style(--s: a b) { #d { color: red } }
            @container (width > var(--w)) { #e { color: green } }</style>
            <div id=o><div id=m><span id=a></span><span id=b></span><span id=c></span><span id=d></span></div><span id=e></span></div>
            <script>
            const c = (id) => getComputedStyle(document.getElementById(id)).color;
            console.log(c('a'), c('b'), c('c'), c('d'), c('e'));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["rgb(0, 128, 0) rgb(0, 128, 0) rgb(0, 128, 0) rgb(0, 0, 0) rgb(0, 128, 0)"]);
    });
}

#[test]
fn container_scrollable() {
    // CSS Conditional 5, 7.5: `scroll-state(scrollable: …)` by how far the container can still scroll, after the layout and
    // after each scroll; `overflow: hidden` is no scrolling for the user.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>.s { container-type: scroll-state; overflow: auto; width: 100px; height: 50px } .h { overflow: hidden }
            .s > div { height: 200px } span { --t: no; --b: no }
            @container scroll-state(scrollable: top) { span { --t: yes } }
            @container scroll-state(scrollable: block-end) { span { --b: yes } }</style>
            <div id=s class=s><div><span id=a></span></div></div><div class='s h'><div><span id=h></span></div></div>
            <script>
            const c = (id) => { const s = getComputedStyle(document.getElementById(id)); return s.getPropertyValue('--t') + s.getPropertyValue('--b'); };
            const before = c('a'); document.getElementById('s').scrollTop = 150;
            console.log(before, c('a'), c('h'));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["noyes yesno nono"]);
    });
}

#[test]
fn container_scrolled() {
    // CSS Conditional 5, 7.5: `scroll-state(scrolled: …)` by the way the last relative scroll went, each axis kept apart;
    // an absolute scroll does not change it. CSSOM View: in `direction: rtl` `scrollLeft` goes from 0 below zero.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>.s { container-type: scroll-state; overflow: scroll; width: 100px; height: 100px } .s > div { height: 600px; width: 600px }
            span { --w: none }
            @container scroll-state(scrolled: top) { span { --w: top } }
            @container scroll-state(scrolled: bottom) { span { --w: bottom } }
            @container scroll-state(scrolled: inline-end) { span { --x: end } }</style>
            <div id=s class=s><div><span id=a></span></div></div><div id=r class=s style='direction: rtl'><div><span id=b></span></div></div>
            <script>
            const s = document.getElementById('s'), r = document.getElementById('r'), w = (id) => getComputedStyle(document.getElementById(id)).getPropertyValue('--w');
            const out = [w('a')];
            s.scrollTop = 200; out.push(w('a'));
            s.scrollBy(0, -50); out.push(w('a'));
            s.scrollBy(100, 0); out.push(w('a'));
            s.scrollBy(0, 300); out.push(w('a'), s.scrollTop);
            r.scrollBy(-150, 0); out.push(r.scrollLeft, getComputedStyle(document.getElementById('b')).getPropertyValue('--x'));
            r.scrollLeft = -10000; out.push(r.scrollLeft);
            console.log(out.join(' '));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["none none top top bottom 450 -150 end -500"]);
    });
}

#[test]
fn container_scrollable_more() {
    // CSS Conditional 5, 7.5: an `::after` block with content is scrolled too; the root answers for the window.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>:root { container-type: scroll-state } body { margin: 0 } #s { height: 5000px }
            .s { container-type: scroll-state; overflow: auto; width: 100px; height: 100px } .s::after { content: ' '; display: block; height: 1000px }
            span { --b: no; --t: no } #r { --b: no; --t: no }
            @container scroll-state(scrollable: bottom) { span, #r { --b: yes } }
            @container scroll-state(scrollable: top) { span, #r { --t: yes } }</style>
            <div id=s><div class=s><span id=a></span></div><p id=r></p></div>
            <script>
            const v = (id) => { const s = getComputedStyle(document.getElementById(id)); return s.getPropertyValue('--t') + s.getPropertyValue('--b'); };
            onload = () => console.log(v('a'), v('r'));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["noyes noyes"]);
        p.page_mut().set_scroll(None, 0.0, 100.0);
        p.run_script("console.log(scrollY, v('r'))", "t").unwrap();
        assert_eq!(lines(&mut p), ["100 yesyes"]);
    });
}

#[test]
fn match_container() {
    // `Element.matchContainer` (CSSWG proposal, PR 13551): the query written again, the answer by the container around now,
    // `SyntaxError` for a query that is not one.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>.c { container-type: inline-size; width: 200px }</style><div id=c class=c><div id=t></div></div>
            <script>
            const t = document.getElementById('t'), q = t.matchContainer('(WIDTH>100px),(width < 50px)');
            const out = [q.query, q.matches];
            document.getElementById('c').style.width = '80px'; out.push(q.matches);
            t.remove(); out.push(q.matches);
            try { t.matchContainer('???') } catch (e) { out.push(e.name) }
            console.log(out.join(' '));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["(width > 100px), (width < 50px) true false false SyntaxError"]);
    });
}

#[test]
fn container_units_elsewhere() {
    // CSS Conditional 5, 7.6: container units in animations (by the containers now), in `@media` (as the small viewport)
    // and in SVG lengths; `container-type` is not animated.
    run(|| {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        (tree.world.styled, tree.world.laid) = (true, true);
        tree.open(
            "<style>#c { container-type: size; width: 200px; height: 100px } #a { position: relative }</style>
            <div id=c><div id=a></div><svg><rect id=r width='10cqw' height='10cqh'/></svg></div>
            <script>
            const a = document.getElementById('a'), r = document.getElementById('r');
            const x = a.animate({ top: ['20cqw', '40cqw'], containerType: ['normal', 'normal'] }, 1000); x.pause(); x.currentTime = 500;
            const out = [getComputedStyle(a).top, matchMedia('(width: 100cqw)').matches, r.width.baseVal.value, r.height.baseVal.value, getComputedStyle(document.getElementById('c')).containerType];
            document.getElementById('c').style.width = '300px'; out.push(getComputedStyle(a).top);
            console.log(out.join(' '));</script>",
        );
        let mut p = Page::new(tree, Limits { max_steps: 100_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["60px true 20 10 size 90px"]);
    });
}

#[test]
fn conditional_small_things() {
    // `container-type` in the order of the grammar, an escaped `!` in a name, brackets left open in `CSS.supports`.
    let mut p = open("<div id=d style='container-type: scroll-state inline-size'></div><script>\
        console.log(d.style.containerType, CSS.supports('container-name', '\\\\!x'), CSS.supports('selector(::details-content:hover'), CSS.supports('(color: red'))</script>");
    assert_eq!(lines(&mut p), ["inline-size scroll-state true true true"]);
}

#[test]
fn attr_and_if() {
    // `attr()` with its kinds and fallbacks, `if()` with `style()`, `media()`, `supports()` and `else` (CSS Values 5).
    let mut p = styled("<style>#d { --n: attr(data-n number); --w: attr(data-n px); --s: attr(data-s); --t: attr(data-c type(<color>), blue); --m: attr(data-x, \"none\"); \
        --i: if(style(--k: 1): one; else: two); --j: if(media(width > 1px): wide; else: narrow); --u: if(supports(display: grid): yes; else: no); --v: if(supports(display: nothing): yes; else: no) } \
        #d { width: attr(data-n px) }</style><div id=d data-n=' 12 ' data-s='a\"b' data-c=red style='--k: 1'></div><script>\
        const c = getComputedStyle(d); console.log(['--n', '--w', '--s', '--t', '--m', '--i', '--j', '--u', '--v'].map((k) => c.getPropertyValue(k)).join('|'))</script>");
    assert_eq!(lines(&mut p), ["12|12px|\"a\\\"b\"|red|\"none\"|one|wide|yes|no"]);
}

#[test]
fn attr_tainted_urls() {
    // What came from an attribute does not make an address; a colour from it may stand beside one (CSS Values 5, 7.7.2).
    let mut p = styled("<style>#d { background-image: image-set(attr(data-u)); color: attr(data-c type(<color>)) } #e { --x: attr(data-u); background-image: image-set(var(--x)) }</style>\
        <div id=d data-u='https://example.com/a.png' data-c=green></div><div id=e data-u='https://example.com/a.png'></div><script>\
        console.log(getComputedStyle(d).backgroundImage, getComputedStyle(d).color, getComputedStyle(e).backgroundImage)</script>");
    assert_eq!(lines(&mut p), ["none rgb(0, 128, 0) none"]);
}

#[test]
fn revert_rule() {
    // `revert-rule`: as if the rule that says it were not there, also from `if()` (CSS Cascade 5).
    let mut p = styled("<style>#d { color: green } #d { color: red; color: revert-rule } #e { color: green } #e { --k: 1; color: if(style(--k: 2): red; else: revert-rule) } #f { color: red; color: revert-rule }</style>\
        <div id=d></div><div id=e></div><div id=f></div><script>console.log(getComputedStyle(d).color, getComputedStyle(e).color, getComputedStyle(f).color, CSS.supports('color', 'revert-rule'))</script>");
    assert_eq!(lines(&mut p), ["rgb(0, 128, 0) rgb(0, 128, 0) rgb(0, 0, 0) true"]);
}

#[test]
fn image_sets() {
    // `image-set()` written back and computed (CSS Images 4): strings as addresses, `1x` when nothing is said, `dppx`.
    let mut p = styled("<div id=d></div><script>d.style.backgroundImage = \"-webkit-image-set('a.png', url(b.png) 192dpi type('image/png'))\"; \
        console.log(d.style.backgroundImage); console.log(getComputedStyle(d).backgroundImage); d.style.backgroundImage = 'image-set(url(a.png) -1x)'; console.log(d.style.backgroundImage)</script>");
    assert_eq!(lines(&mut p), ["image-set(url(\"a.png\") 1x, url(\"b.png\") 192dpi type(\"image/png\"))", "image-set(url(\"https://exemplu.ro/a.png\") 1dppx, url(\"https://exemplu.ro/b.png\") 2dppx type(\"image/png\"))", "image-set(url(\"a.png\") 1x, url(\"b.png\") 192dpi type(\"image/png\"))"]);
}

#[test]
fn cascade_layers() {
    // `@layer`: the order in which layers first appear, sub-layers below what their layer says itself, what is in no layer
    // above all, `!important` the other way round, `revert-layer` to the layer below (CSS Cascade 5).
    let mut p = styled("<style>@layer b, a; @layer a { #d { color: green } } @layer b { #d { color: red } } \
        @layer { #e { color: green } @layer { #e { color: red } } } #f { color: green } @layer { #f#f { color: red } } \
        @layer x { #g { color: green !important } } #g { color: red !important } @layer y { #h { color: green } } #h { color: revert-layer }</style>\
        <div id=d></div><div id=e></div><div id=f></div><div id=g></div><div id=h></div><script>\
        console.log(['d', 'e', 'f', 'g', 'h'].map((x) => getComputedStyle(document.getElementById(x)).color).join(' '))</script>");
    assert_eq!(lines(&mut p), ["rgb(0, 128, 0) rgb(0, 128, 0) rgb(0, 128, 0) rgb(0, 128, 0) rgb(0, 128, 0)"]);
}

#[test]
fn layered_named_rules() {
    // Among `@property` rules for one name and `@keyframes` rules of one name, the strongest layer wins (what is in none
    // above all), then the later one (CSS Cascade 5, 6.4.3).
    let mut p = styled("<style>@layer base, top; #d { color: var(--c) } @layer top { @property --c { syntax: '<color>'; inherits: false; initial-value: green } } \
        @layer base { @property --c { syntax: '<color>'; inherits: false; initial-value: red } } \
        #e { animation: k 1s paused } @keyframes k { from { color: green } } @layer { @keyframes k { from { color: red } } }</style>\
        <div id=d></div><div id=e></div><script>\
        console.log(['d', 'e'].map((x) => getComputedStyle(document.getElementById(x)).color).join(' '))</script>");
    assert_eq!(lines(&mut p), ["rgb(0, 128, 0) rgb(0, 128, 0)"]);
}

#[test]
fn scope_rules() {
    // `@scope`: roots, limits (also `to (:scope)`), `:scope` and the implicit `:scope` in front, no root without `:scope`,
    // the parent of the sheet when there is no start, declarations said right in it (CSS Cascade 6, 2.5).
    let mut p = styled("<style>@scope (.a) to (.c) { span { color: green } .a { color: red } :scope { z-index: 1 } } \
        @scope (.x) to (:scope) { * { color: red } }</style>\
        <div class=a id=a><span id=s1></span><div class=c><span id=s2></span></div></div><span id=s3></span>\
        <div class=x><span id=s4></span></div><div id=w><style>@scope { b { z-index: 2 } z-index: 3 }</style><b id=b></b></div><b id=b2></b><script>\
        const c = (x) => getComputedStyle(document.getElementById(x));\
        console.log([c('s1').color, c('s2').color, c('s3').color, c('a').color, c('a').zIndex, c('s4').color, c('b').zIndex, c('b2').zIndex, c('w').zIndex].join(' '))</script>");
    assert_eq!(lines(&mut p), ["rgb(0, 128, 0) rgb(0, 0, 0) rgb(0, 0, 0) rgb(0, 0, 0) 1 rgb(0, 0, 0) 2 auto 3"]);
}

#[test]
fn scope_proximity() {
    // Specificity first, then the nearer root, then the order; `@scope` in `@scope`; a deep chain stays quick.
    let mut p = styled("<style>@scope (.l) { span { color: rgb(1, 1, 1) } } @scope (.d) { span { color: rgb(2, 2, 2) } } \
        @scope (.o) { span[id] { z-index: 5 } } @scope (.i) { [id] { z-index: 6 } } \
        @scope (.o) { @scope (> .i) { :scope { order: 7 } } }</style>\
        <div class='l o'><div class='d i'><span id=s></span></div></div><script>\
        const x = getComputedStyle(document.getElementById('s')), i = getComputedStyle(document.querySelector('.i'));\
        console.log([x.color, x.zIndex, i.order].join(' '))</script>");
    assert_eq!(lines(&mut p), ["rgb(2, 2, 2) 5 7"]);
}

#[test]
fn font_longhands() {
    // CSS Fonts 4: what may stand together, the shortest writing, and a few computed values.
    let mut p = styled("<div id=d></div><script>\
        const s = (k, v) => { d.style[k] = ''; d.style[k] = v; return d.style[k] || '-'; };\
        console.log([s('fontVariantLigatures', 'no-contextual common-ligatures'), s('fontVariantNumeric', 'lining-nums oldstyle-nums'), s('fontFeatureSettings', '\"dlig\" 1, \"smcp\" on, \"liga\" off'), \
        s('fontFeatureSettings', '\"aaaaa\"'), s('fontVariationSettings', \"'wght' 100px\"), s('fontLanguageOverride', '\"ENG \"'), s('fontWeight', '0'), s('fontStyle', 'oblique 0deg'), \
        s('fontSizeAdjust', 'ex-height 0.5'), s('fontFamily', 'cursive serif'), s('fontVariantAlternates', 'styleset(a,b) swash(c)')].join(' | '));\
        d.style.cssText = 'font-weight: normal; font-feature-settings: \"tnum\", \"hist\"; font-stretch: condensed';\
        const c = getComputedStyle(d); console.log([c.fontWeight, c.fontFeatureSettings, c.fontStretch].join(' | '))</script>");
    assert_eq!(lines(&mut p), [
        "common-ligatures no-contextual | - | \"dlig\", \"smcp\", \"liga\" 0 | - | - | \"ENG\" | - | normal | 0.5 | - | styleset(a, b) swash(c)",
        "400 | \"hist\", \"tnum\" | 75%",
    ]);
}

#[test]
fn imports_in_place() {
    // `@import` when the page engine brings files itself: read at once and put in place with `scope()`, `layer()` and the
    // conditions; a named layer whose sheet did not come is still in the order; `load` on `<style>` (a sheet that is not there
    // is only missing); `@supports` tests.
    let mut p = styled("<style>@import url(data:text/css,b%7Bcolor:green%7D) scope((.s)); \
        @import url('data:text/css,i{z-index:2}') layer(A) (min-width: 1px); @import url(nu.css) layer(B); \
        @import url('data:text/css,i{top:1px}') (max-width: 1px); @import url('data:text/css,i{left:2px}') supports(display: block !important); \
        @layer B { i { order: 1 } } @layer A { i { order: 2 } }</style>\
        <div class=s><b id=b1></b></div><b id=b2></b><i id=i></i><script>\
        const c = (x) => getComputedStyle(document.getElementById(x));\
        const s = document.createElement('style'); s.textContent = '@import url(nu.css);'; s.onload = () => console.log('load'); s.onerror = () => console.log('error'); document.head.append(s);\
        console.log([c('b1').color, c('b2').color, c('i').zIndex, c('i').order, c('i').top, c('i').left].join(' '))</script>");
    assert_eq!(lines(&mut p), ["rgb(0, 128, 0) rgb(0, 0, 0) 2 1 auto 2px", "load"]);
}

#[test]
fn font_face_descriptors() {
    // CSS Fonts 4: the descriptors of `@font-face`, what may be said and how it is written back; a wrong source of `src` is left out.
    let mut p = styled("<style id=s>@font-face { font-family: A; src: local(two  idents), url(x.ttf) format(opentype) tech(color-COLRv0, variations), \
        url(y.ttf) tech(xyzzy), url(z.ttf) format(\"woff2\"); font-weight: 500 500; font-style: oblique 0deg 10deg; font-stretch: auto; \
        size-adjust: -1%; ascent-override: 90%; font-display: swap }</style><script>\
        const r = s.sheet.cssRules[0].style; r.fontWeight = 'lighter'; console.log(r.cssText); r.fontWeight = '1000.5'; r.fontStyle = 'oblique 20deg 20deg'; r.fontWeight = 'bold 100';\
        console.log([r.fontWeight, r.fontStyle].join(' | '))</script>");
    assert_eq!(lines(&mut p), [
        "font-family: A; src: local(\"two idents\"), url(\"x.ttf\") format(opentype) tech(color-colrv0, variations), url(\"z.ttf\") format(\"woff2\"); font-weight: 500; font-style: oblique 0deg 10deg; font-stretch: auto; ascent-override: 90%; font-display: swap;",
        "bold 100 | oblique 20deg",
    ]);
}

#[test]
fn font_shorthand() {
    // CSS Fonts 4, 2.8: `font` taken apart in the cascade (what is wrong sets nothing), the longhands it sets back, the fonts of the
    // system, and `getComputedStyle().font` put together from the computed longhands.
    let mut p = styled("<div id=d style='font-variant-ligatures: none'><i id=a style='font: oblique 30deg calc(200 + 300) condensed 20px/1.5 \"A B\", serif'></i>\
        <i id=b style='font: 0.9 24px x'></i><i id=c style='font: menu'></i></div><script>\
        const c = (x) => getComputedStyle(document.getElementById(x));\
        console.log([c('a').fontStyle, c('a').fontWeight, c('a').fontStretch, c('a').fontSize, c('a').lineHeight, c('a').fontFamily, c('a').fontVariantLigatures].join(' | '));\
        console.log([c('a').font, c('b').fontSize, c('c').font].join(' | '))</script>");
    assert_eq!(lines(&mut p), [
        "oblique 30deg | 500 | 75% | 20px | 30px | \"A B\", serif | normal",
        "oblique 30deg 500 condensed 20px / 30px \"A B\", serif | 16px | 13px system-ui",
    ]);
}

#[test]
fn palette_mix_and_values() {
    // CSS Fonts 4, 9.2–9.3: `palette-mix()` written back with the percentages filled in, as computed and between two
    // palettes in a transition; `@font-palette-values` keeps only right descriptors of absolute colours.
    let mut p = styled("<style>@font-palette-values --p { font-family: a, serif; font-family: b; base-palette: \"x\"; base-palette: 2;\
        override-colors: 0 currentcolor; override-colors: 1 #123; font-weight: 4 } @font-palette-values A { }</style>\
        <i id=a style='font-palette: palette-mix(in oklab, 30% light, dark)'></i><i id=b style='font-palette: palette-mix(in srgb, dark calc(50%), light)'></i>\
        <i id=c style='font-palette: palette-mix(in oklab, dark 150%, light)'></i><script>\
        const r = document.styleSheets[0].cssRules, c = (x) => document.getElementById(x);\
        console.log([r.length, r[0].fontFamily, r[0].basePalette, r[0].overrideColors, r[0].cssText.includes('font-weight')].join(' | '));\
        console.log([c('a').style.fontPalette, getComputedStyle(c('b')).fontPalette, c('c').style.fontPalette].join(' | '))</script>");
    assert_eq!(lines(&mut p), ["1 | b | 2 | 1 rgb(17, 34, 51) | false", "palette-mix(light 30%, dark 70%) | palette-mix(in srgb, dark, light) | "]);
}

#[test]
fn font_synthesis_parts() {
    // CSS Fonts 4, 3.8: the shorthand from its four longhands (`oblique-only`, `position`), and all of them inherited.
    let mut p = styled("<div id=d style='font-synthesis: position oblique-only; font-variant: small-caps ordinal'><i id=a></i></div><script>\
        const d = document.getElementById('d'), a = getComputedStyle(document.getElementById('a'));\
        console.log([d.style.fontSynthesis, d.style.fontSynthesisWeight, d.style.fontSynthesisStyle, a.fontSynthesis, a.fontSynthesisPosition, a.fontVariantCaps, a.fontVariantNumeric].join(' | '))</script>");
    assert_eq!(lines(&mut p), ["oblique-only position | none | oblique-only | oblique-only position | auto | small-caps | ordinal"]);
}

#[test]
fn font_feature_values() {
    // CSS Fonts 4, 6.9: the blocks merged in their fixed order, names at their first place with their last value, what is
    // wrong left out; the maps are live and always the same objects.
    let mut p = styled("<style>@font-feature-values Ex { @styleset { b: 1 2; a: -1; c: 3; b: 4; } font-display: swap; @swash { x: 1 2; y: 5; }\
        @blah { z: 1 } } @font-feature-value X { }</style><script>\
        const r = document.styleSheets[0].cssRules;\
        console.log([r.length, r[0].cssText, r[0].styleset === r[0].styleset, [...r[0].styleset.keys()].join()].join(' | '));\
        r[0].swash.set('q', [7]); r[0].styleset.delete('b');\
        console.log(r[0].cssText)</script>");
    assert_eq!(lines(&mut p), [
        "1 | @font-feature-values Ex { font-display: swap; @swash { y: 5; } @styleset { b: 4; c: 3; } } | true | b,c",
        "@font-feature-values Ex { font-display: swap; @swash { y: 5; q: 7; } @styleset { c: 3; } }",
    ]);
}

#[test]
fn fonts_and_reverts() {
    // CSS Fonts 4: `font-feature-settings` computed short, `font-style` held after a sum, a width in `font` as a keyword.
    // CSS Cascade 5: `all: revert`, `revert-rule` to what is under it, a cycle with `revert-layer` as `unset`.
    let mut p = styled("<style>div { display: inline } .r { all: revert } #f { font-feature-settings: \"vert\" 1, \"aalt\" off }\
        @layer { #c { color: green } } @layer { #c { color: red } #c { color: revert-layer } } @layer { #c { color: revert-rule } }\
        @layer a { #y { color: revert-rule !important } } @layer b { #y { color: revert-layer } }</style>\
        <div id=r class=r></div><i id=f style='font-style: oblique calc(6 * 20deg)'></i><b id=c></b><p style='color: blue'><b id=y></b></p><script>\
        const c = (x) => getComputedStyle(document.getElementById(x)), s = document.getElementById('f').style;\
        s.fontStretch = '62.5%'; s.fontSize = '10px'; s.fontFamily = 'serif';\
        console.log([c('r').display, c('f').fontFeatureSettings, c('f').fontStyle, c('c').color, c('y').color].join(' | '));\
        console.log(s.font)</script>");
    assert_eq!(lines(&mut p), ["block | \"aalt\" 0, \"vert\" | oblique 90deg | rgb(0, 128, 0) | rgb(0, 0, 255)", ""]);
}

#[test]
fn font_sizes_worked_out() {
    // CSS Fonts 4, 2.5: a sum in `font-size` is worked out in px (of the parent, of the root, never below zero);
    // HTML 15.3.5: `<font size>`.
    let mut p = styled("<style>:root { font-size: 12px; line-height: 20px } #a { font-size: 40px }</style>\
        <div id=a><i id=b style='font-size: calc(30% + 40px)'></i><i id=c style='font-size: calc(10px - 0.5em)'></i>\
        <i id=d style='font-size: calc(sign(1rem - 1px) * 2rem)'></i><i id=e style='font-size: 1lh'></i></div>\
        <font id=f size=+2></font><font id=g size=1></font><font id=h size=x></font><script>\
        const c = (x) => getComputedStyle(document.getElementById(x)).fontSize;\
        console.log(['b', 'c', 'd', 'e', 'f', 'g', 'h'].map(c).join(' '))</script>");
    assert_eq!(lines(&mut p), ["52px 0px 24px 20px 24px 10px 12px"]);
}

#[test]
fn font_names_and_moving_letters() {
    // CSS Fonts 4, 4.1: reserved words inside a name of several words; an unknown function is no name.
    // In animations: values held within their ranges, ends with `sign()` worked out, widths as percentages.
    let mut p = styled("<div id=t></div><div style='font-stretch: ultra-expanded'><div id=u></div></div><script>\
        const t = document.getElementById('t'), s = t.style, c = getComputedStyle(t);\
        s.fontFamily = 'initial bongo'; const a = s.fontFamily; s.fontFamily = 'simple()'; console.log(a + ' | ' + s.fontFamily);\
        const go = (el, k, f, at) => { const x = el.animate(f, 1000); x.pause(); x.currentTime = at; const v = getComputedStyle(el)[k]; x.cancel(); return v; };\
        const u = document.getElementById('u');\
        s.fontWeight = '700'; console.log([go(t, 'fontWeight', [{ fontWeight: '500', composite: 'add' }, { fontWeight: '500', composite: 'add' }], 500),\
          go(t, 'fontStyle', { fontStyle: ['oblique -90deg', 'oblique 90deg'] }, 500), go(t, 'fontStretch', { fontStretch: ['100%', 'calc(sign(20rem - 20px) * 180%)'] }, 500),\
          go(u, 'fontStretch', { fontStretch: ['initial', 'inherit'] }, 300)].join(' | '))</script>");
    assert_eq!(lines(&mut p), ["initial bongo | initial bongo", "1000 | normal | 140% | 130%"]);
}

#[test]
fn math_depth_and_style() {
    // MathML Core, 3.3–3.4: both inherited; `math-depth` a whole number, by itself or from the parent's.
    let mut p = styled("<div style='math-depth: 5; math-style: compact'><i id=a></i><i id=b style='math-depth: auto-add'></i>\
        <i id=c style='math-depth: add(-15)'></i><i id=d style='math-depth: 3.14'></i><i id=e style='math-depth: add(calc(3*4 - 5))'></i></div><script>\
        const c = (x) => getComputedStyle(document.getElementById(x));\
        console.log(['a', 'b', 'c', 'd', 'e'].map((x) => c(x).mathDepth).join(' ') + ' ' + c('a').mathStyle)</script>");
    assert_eq!(lines(&mut p), ["5 6 -10 5 12 compact"]);
}

#[test]
fn the_root_is_a_block() {
    // CSS Display 3, 2.7: the root's box is a block one; `initial` is not what the browser's sheet says.
    let mut p = styled("<style>:root { display: inline-flex; view-transition-name: initial }</style><script>\
        const c = getComputedStyle(document.documentElement); console.log(c.display + ' ' + c.viewTransitionName);\
        document.documentElement.style.display = 'contents'; console.log(c.display)</script>");
    assert_eq!(lines(&mut p), ["flex none", "block"]);
}

/// A font file with only a `name` table (Windows, US English): family, style, full name, PostScript name.
fn tiny_font(family: &str, style: &str, full: &str, postscript: &str) -> Vec<u8> {
    let texts = [(1u16, family), (2, style), (4, full), (6, postscript)];
    let mut strings = Vec::new();
    let mut table = vec![0, 0, 0, 4, 0, (6 + 12 * 4) as u8];
    for (id, t) in texts {
        let b: Vec<u8> = t.encode_utf16().flat_map(|c| c.to_be_bytes()).collect();
        for v in [3u16, 1, 0x409, id, b.len() as u16, strings.len() as u16] {
            table.extend(v.to_be_bytes());
        }
        strings.extend(b);
    }
    table.extend(strings);
    let mut f = vec![0, 1, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0];
    f.extend(b"name");
    f.extend([0u8; 4]);
    f.extend(28u32.to_be_bytes());
    f.extend((table.len() as u32).to_be_bytes());
    f.extend(table);
    f
}

/// Local Font Access: the fonts that the page engine gives, after the person allows it.
#[test]
fn fonts_of_the_computer() {
    run(|| {
        let a = tiny_font("Zeta", "Bold", "Zeta Bold", "Zeta-Bold");
        let b = tiny_font("Alfa", "Regular", "Alfa", "Alfa-Regular");
        let bad = tiny_font("Rea", "Regular", "Rea", "Rea (veche)");
        assert_eq!(cyber_pagina::fonturi::names(&a)[0].full, "Zeta Bold");
        assert!(cyber_pagina::fonturi::names(&bad).is_empty());
        // (Broken files give no font, or one, and never bring anything down.)
        let mut seed = 7u32;
        for _ in 0..20_000 {
            let mut f = a.clone();
            for _ in 0..1 + seed % 4 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let i = (seed >> 8) as usize % f.len();
                f[i] = (seed >> 16) as u8;
            }
            if seed % 5 == 0 {
                f.truncate((seed >> 4) as usize % f.len());
            }
            assert!(cyber_pagina::fonturi::names(&f).len() <= 1);
        }
        let page = "<script>const show = (l) => l.map((f) => [f instanceof FontData, f.postscriptName, f.fullName, f.family, f.style].join('/')).join(' ');\
            queryLocalFonts().then(() => console.log('?'), (e) => console.log('fara voie', e.name));\
            window.go = async () => { console.log(show(await queryLocalFonts())); console.log(show(await queryLocalFonts({ postscriptNames: ['Zeta-Bold', 'Rea'] })));\
              const blob = await (await queryLocalFonts())[1].blob(); console.log(blob.type, blob.size, new Uint8Array(await blob.arrayBuffer())[1]); };</script>";
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        tree.world.local_fonts = Some(vec![a.clone(), b, bad]);
        tree.open(page);
        let mut p = Page::new(tree, Limits { max_steps: 20_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["fara voie SecurityError"]);
        p.page_mut().world.permissions.insert("local-fonts".into(), 2);
        p.permissions_changed();
        p.run_script("go()", "").unwrap();
        assert_eq!(lines(&mut p), ["true/Alfa-Regular/Alfa/Alfa/Regular true/Zeta-Bold/Zeta Bold/Zeta/Bold", "true/Zeta-Bold/Zeta Bold/Zeta/Bold", format!("application/octet-stream {} 1", a.len()).as_str()]);
        p.page_mut().world.permissions.insert("local-fonts".into(), 0);
        p.permissions_changed();
        p.run_script("queryLocalFonts().then((l) => console.log('nu', l.length))", "").unwrap();
        assert_eq!(lines(&mut p), ["nu 0"]);
        // Without fonts from the page engine the function is not there.
        let mut q = open("<script>console.log('queryLocalFonts' in window, typeof FontData, 'EyeDropper' in window)</script>");
        assert_eq!(lines(&mut q), ["false undefined false"]);
    });
}

/// The EyeDropper API: one at a time, after a press; the colour, giving up and the AbortSignal.
#[test]
fn eyedropper() {
    run(|| {
        let page = "<button id=b>pipeta</button><script>const d = new EyeDropper(); let step = 0;\
            d.open().catch((e) => console.log('fara apasare', e.name));\
            b.onclick = () => { step++;\
              if (step === 1) { d.open().then((r) => console.log('ales', r.sRGBHex)); new EyeDropper().open().catch((e) => console.log('a doua', e.name)); }\
              if (step === 2) d.open().catch((e) => console.log('renunta', e.name));\
              if (step === 3) { const c = new AbortController(); d.open({ signal: c.signal }).catch((e) => console.log('oprit', e.name)); c.abort(); }\
              if (step === 4) d.open({ signal: AbortSignal.abort('gata') }).catch((e) => console.log('dinainte', e)); };</script>";
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/pagina.html".into();
        tree.world.now_ms = Some(now);
        tree.world.eyedropper = true;
        tree.open(page);
        let mut p = Page::new(tree, Limits { max_steps: 20_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        assert_eq!(lines(&mut p), ["fara apasare NotAllowedError"]);
        let click = |p: &mut Page<Arbore>| {
            let n = Some(by_id(p, "b"));
            for k in ["move", "down", "up"] {
                p.mouse(k, n, 1.0, 1.0, 0);
            }
        };
        click(&mut p);
        assert_eq!(lines(&mut p), ["a doua InvalidStateError"]);
        p.colour_picked(1, Some([255, 0, 16]));
        p.colour_picked(1, Some([1, 2, 3]));
        assert_eq!(lines(&mut p), ["ales #ff0010"]);
        click(&mut p);
        p.colour_picked(2, None);
        assert_eq!(lines(&mut p), ["renunta AbortError"]);
        click(&mut p);
        click(&mut p);
        assert_eq!(lines(&mut p), ["oprit AbortError", "dinainte gata"]);
        assert_eq!(p.page().world.droppers, [(1, true), (2, true), (3, true), (3, false)]);
    });
}

/// WebCodecs: the coded pieces of films and sounds, and their copies.
#[test]
fn encoded_chunks() {
    run(|| {
        let mut p = open("<script>const c = new EncodedVideoChunk({ type: 'key', timestamp: -5, duration: 40, data: new Uint8Array([1, 2, 3]) });\
            const out = new Uint8Array(3); c.copyTo(out);\
            const buf = new ArrayBuffer(2); const a = new EncodedAudioChunk({ type: 'delta', timestamp: 7, data: buf, transfer: [buf] });\
            const bad = []; for (const f of [() => new EncodedVideoChunk({ type: 'x', timestamp: 0, data: out }), () => c.copyTo(new Uint8Array(2)), () => new EncodedVideoChunk({ type: 'key', data: out })]) try { f(); bad.push('?') } catch (e) { bad.push(e.name) }\
            try { history.pushState({ c }, '') } catch (e) { bad.push(e.name) }\
            const copy = structuredClone(c), o2 = new Uint8Array(3); copy.copyTo(o2);\
            console.log([c.type, c.timestamp, c.duration, c.byteLength, [...out].join(''), String(a.duration), a.byteLength, buf.detached, bad.join(), copy instanceof EncodedVideoChunk, copy.timestamp, [...o2].join('')].join(' '))</script>");
        assert_eq!(lines(&mut p), ["key -5 40 3 123 null 2 true TypeError,TypeError,TypeError,DataCloneError true -5 123"]);
    });
}

/// WebCodecs: VideoDecoder with VP8 (the decoder of `cyber_media`), its queue, its errors.
#[test]
fn decoding_vp8_with_webcodecs() {
    run(|| {
        let (w, h) = (32usize, 16usize);
        let y: Vec<u8> = (0..w * h).map(|i| (i % w * 8) as u8).collect();
        let (u, v) = (vec![90u8; 16 * 8], vec![160u8; 16 * 8]);
        let mut enc = cyber_media::vp8::Encoder::new(w as u32, h as u32, 0.9).unwrap();
        let key = enc.encode(&y, &u, &v).unwrap();
        let first = enc.reconstruction().0[5 * w + 9];
        let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
        let mut p = open(&format!("<script>const key = Uint8Array.fromHex('{hex}'); const log = [];\
            const d = new VideoDecoder({{ output: (f) => {{ const b = new Uint8Array(f.allocationSize()); f.copyTo(b).then(() => {{ log.push(['out', f.format, f.codedWidth, f.codedHeight, f.timestamp, b[5 * 32 + 9]].join(' ')); f.close(); }}); }}, error: (e) => log.push('error ' + e.name) }});\
            d.ondequeue = () => log.push('dequeue ' + d.decodeQueueSize);\
            (async () => {{\
              log.push((await VideoDecoder.isConfigSupported({{ codec: 'vp8' }})).supported, (await VideoDecoder.isConfigSupported({{ codec: 'vp9' }})).supported);\
              d.configure({{ codec: 'vp8' }});\
              try {{ d.decode(new EncodedVideoChunk({{ type: 'delta', timestamp: 0, data: key }})) }} catch (e) {{ log.push(e.name) }}\
              d.decode(new EncodedVideoChunk({{ type: 'key', timestamp: 7, data: key }}));\
              log.push('queue ' + d.decodeQueueSize);\
              await d.flush();\
              d.decode(new EncodedVideoChunk({{ type: 'key', timestamp: 8, data: new Uint8Array(3) }}));\
              try {{ await d.flush() }} catch (e) {{ log.push('flush ' + e.name, d.state) }}\
              console.log(log.join(' | '));\
            }})();</script>"));
        assert_eq!(lines(&mut p), [format!("true | false | DataError | queue 1 | out I420 32 16 7 {first} | dequeue 0 | error EncodingError | flush EncodingError | closed")]);
    });
}

/// WebCodecs: VideoEncoder with VP8 (our encoder), then back through VideoDecoder.
#[test]
fn encoding_vp8_with_webcodecs() {
    run(|| {
        let mut p = open("<script>const log = []; (async () => {\
            log.push((await VideoEncoder.isConfigSupported({ codec: 'vp8', width: 32, height: 16 })).supported, (await VideoEncoder.isConfigSupported({ codec: 'vp8', width: 32, height: 16, scalabilityMode: 'L1T3' })).supported);\
            try { new VideoEncoder({}).configure({}) } catch (e) { log.push(e.name) }\
            const dec = new VideoDecoder({ output: (f) => { const b = new Uint8Array(f.allocationSize()); f.copyTo(b); log.push('frame ' + f.timestamp + ' ' + f.codedWidth + 'x' + f.codedHeight + ' ' + (Math.abs(b[0] - 81) < 6)); f.close(); }, error: (e) => log.push('dec ' + e.name) });\
            const enc = new VideoEncoder({ output: (c, m) => { log.push(c.type + ' ' + c.timestamp + ' ' + (m.decoderConfig ? m.decoderConfig.codec + ' ' + m.decoderConfig.codedWidth : '-')); if (m.decoderConfig) dec.configure(m.decoderConfig); dec.decode(c); }, error: (e) => log.push('enc ' + e.name) });\
            enc.configure({ codec: 'vp8', width: 32, height: 16, bitrate: 2000000 });\
            const cv = new OffscreenCanvas(32, 16), g = cv.getContext('2d'); g.fillStyle = 'rgb(255, 0, 0)'; g.fillRect(0, 0, 32, 16);\
            for (let i = 0; i < 3; i++) { const f = new VideoFrame(cv, { timestamp: i * 10 }); enc.encode(f, { keyFrame: i === 2 }); f.close(); }\
            log.push('queue ' + enc.encodeQueueSize);\
            await enc.flush(); await dec.flush();\
            const f = new VideoFrame(cv, { timestamp: 0, rotation: 90 }); try { enc.encode(f) } catch (e) { log.push(e.name) }\
            console.log(log.join(' | '));\
          })();</script>");
        assert_eq!(lines(&mut p), ["true | false | TypeError | queue 3 | key 0 vp8 32 | delta 10 - | key 20 - | frame 0 32x16 true | frame 10 32x16 true | frame 20 32x16 true | DataError"]);
    });
}
