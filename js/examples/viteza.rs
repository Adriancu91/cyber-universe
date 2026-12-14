//! The fixed speed test (navigator/CLAUDE.md §4, fixed at J4, 14 Dec 2026; do not change the programs):
//! `cargo run --release --example viteza`. Each program runs 3 times; the best time counts. The sum of the
//! best times (ms) is the figure written in the state file.
use cyber_js::{Engine, Host, Limits};
use std::time::Instant;

struct H;
impl Host for H {}

const PROGRAMS: [(&str, &str); 6] = [
    (
        "bucle și aritmetică",
        "var s = 0; for (var i = 0; i < 3000000; i++) { s = (s + i * 7) % 1000003; } if (s !== 315) throw new Error('bucle: ' + s);",
    ),
    (
        "apeluri și închideri",
        "function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); } var mk = function (k) { return function (x) { return x + k; }; };
         var f = mk(3), t = 0; for (var i = 0; i < 200000; i++) t = f(t) % 997; if (fib(24) !== 46368) throw new Error('fib');",
    ),
    (
        "obiecte și proprietăți",
        "var a = []; for (var i = 0; i < 100000; i++) a.push({ x: i, y: { z: i % 13 } });
         var s = 0; for (var j = 0; j < a.length; j++) s += a[j].x * a[j].y.z; if (s <= 0) throw new Error('obj');",
    ),
    (
        "șiruri",
        "var p = []; for (var i = 0; i < 50000; i++) p.push('k' + i.toString(16)); var s = p.join(',');
         var parts = s.split(','); if (parts.length !== 50000 || s.indexOf('kc34f') < 0) throw new Error('str');",
    ),
    (
        "tablouri și sortare",
        "var a = []; var x = 12345; for (var i = 0; i < 20000; i++) { x = (x * 1103515245 + 12345) % 2147483648; a.push(x); }
         a.sort(function (p, q) { return p - q; }); for (var k = 1; k < a.length; k++) if (a[k - 1] > a[k]) throw new Error('sort');
         var m = a.map(function (v) { return v % 1000; }).filter(function (v) { return v > 500; }); if (!m.length) throw new Error('map');",
    ),
    (
        "clase, generatoare, tablouri tipate",
        "class P { constructor(x) { this.x = x; } get d() { return this.x * 2; } }
         function* g(n) { for (let i = 0; i < n; i++) yield new P(i).d; }
         let s = 0; for (const v of g(100000)) s += v; const f = new Float64Array(100000); for (let i = 0; i < f.length; i++) f[i] = i / 3;
         let t = 0; for (let i = 0; i < f.length; i++) t += f[i]; if (s !== 9999900000 || t < 1) throw new Error('gen');",
    ),
];

fn main() {
    let mut total = 0.0;
    for (name, src) in PROGRAMS {
        let mut best = f64::INFINITY;
        for _ in 0..3 {
            let mut e = Engine::new(H, Limits { max_steps: 2_000_000_000, ..Limits::default() });
            let t0 = Instant::now();
            let r = e.eval_script(src, "viteza.js");
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            if let Err(err) = r {
                println!("EROARE {name}: {err:?}");
                std::process::exit(1);
            }
            best = best.min(ms);
        }
        println!("{name:40} {best:9.1} ms");
        total += best;
    }
    println!("VITEZA total {total:.0} ms");
}
