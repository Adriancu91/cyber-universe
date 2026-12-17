//! WebGL: two pages that check themselves (`tests/webgl/`), and programs that try to stop or break the machine.

use cyber_pagina::arbore::Arbore;
use cyber_pagina::{Limits, Page};

fn run(html: &str) -> Vec<String> {
    let html = html.to_string();
    let work = move || {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/webgl.html".into();
        tree.open(&html);
        let mut p = Page::new(tree, Limits { max_steps: 2_000_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        for _ in 0..100 {
            if p.next_timer().is_none() {
                break;
            }
            p.run_timer();
        }
        p.page_mut().world.lines.drain(..).collect()
    };
    std::thread::Builder::new().stack_size(16 << 20).spawn(work).unwrap().join().unwrap()
}

#[test]
fn the_shader_language() {
    assert_eq!(run(include_str!("webgl/limbaj.html")), ["ok 93 bad 0"]);
}

#[test]
fn what_is_drawn() {
    assert_eq!(run(include_str!("webgl/stare.html")), ["ok 57 bad 0", "ok 58 bad 0"]);
}

/// Deep, long, endless and recursive programs end with an error; an endless drawing loses the context.
#[test]
fn programs_that_never_end() {
    let l = run("<canvas id=c width=4 height=4></canvas><script>\
        const gl = c.getContext('webgl2'), sh = (t, s) => { const x = gl.createShader(t); gl.shaderSource(x, '#version 300 es\\nprecision highp float;\\n' + s); gl.compileShader(x); return x; };\
        const bad = (s) => !gl.getShaderParameter(sh(gl.FRAGMENT_SHADER, 'out vec4 o;' + s), gl.COMPILE_STATUS);\
        console.log([bad('void main() { o.x = ' + '('.repeat(9e4) + '1.0; }'), bad('void main() {' + '{'.repeat(9e4) + '}'), bad('void main() { o.x = ' + '- '.repeat(9e4) + '1.0; }'), bad('float f(int i) { return f(i); } void main() { o.x = f(1); }'),\
          bad('\\n#define A B B B B B B B B\\n#define B C C C C C C C C\\n#define C D D D D D D D D\\n#define D E E E E E E E E\\n#define E F F F F F F F F\\n#define F G G G G G G G G\\n#define G + 1.0 + 1.0\\nvoid main() { o.x = 1.0 A; }'), bad('float a[99999999]; void main() { }')].join());\
        c.addEventListener('webglcontextlost', () => console.log('lost'));\
        const p = gl.createProgram(); gl.attachShader(p, sh(gl.VERTEX_SHADER, 'void main() { gl_Position = vec4(0, 0, 0, 1); gl_PointSize = 9.0; }')); gl.attachShader(p, sh(gl.FRAGMENT_SHADER, 'out vec4 o; void main() { while (true) o.x += 1.0; }'));\
        gl.linkProgram(p); gl.useProgram(p); gl.drawArrays(gl.POINTS, 0, 1); console.log(gl.isContextLost());</script>");
    assert_eq!(l, ["true,true,true,true,true,true", "true", "lost"]);
}
