//! WebAssembly: reading, checking and running modules, the objects scripts see, and the garbage collector meanwhile.
//! (The large sets are in web-platform-tests, `wasm/`: see `navigator/pagina/PROGRES.md`.)

use cyber_js::{Engine, Host, Limits};

struct Page(Vec<String>);
impl Host for Page {
    fn print(&mut self, s: &str) {
        self.0.push(s.into());
    }
}

/// A small maker of modules: `mod(types, imports, functions, rest…)`; every part is a list of bytes.
const TOOLS: &str = r#"
const len = (b) => { const o = []; let n = b.length; do { let x = n & 127; n >>= 7; o.push(n ? x | 128 : x); } while (n); return [...o, ...b]; };
const vec = (l) => [...len(l).slice(0, len(l).length - l.length), ...l.flat()];
const part = (id, l) => [id, ...len(vec(l))];
const str = (s) => len([...s].map((c) => c.charCodeAt(0)));
const body = (locals, ...code) => len([...vec(locals), ...code, 11]);
const make = (...parts) => new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, ...parts.flat()]);
const run = (imports, ...parts) => new WebAssembly.Instance(new WebAssembly.Module(make(...parts)), imports).exports;
const I = 0x7f, L = 0x7e, F = 0x7d, D = 0x7c, X = 0x6f, R = 0x70;
const name = (f) => { try { f(); return 'ok'; } catch (e) { return e.name; } };
"#;

fn out(code: &str) -> String {
    let mut e = Engine::new(Page(Vec::new()), Limits { max_steps: 400_000_000, ..Limits::default() });
    if let Err(x) = e.eval_script(&format!("{{{TOOLS}\n{code}}}"), "t.js") {
        panic!("{x:?}");
    }
    e.run_jobs().expect("jobs");
    e.host().0.join("\n")
}

#[test]
fn calls_itself_and_loops() {
    // fib; a loop that adds 1..n as 64-bit numbers.
    let code = "const x = run({}, part(1, [[0x60, 1, I, 1, I], [0x60, 1, I, 1, L]]), part(3, [0, 1]),
        part(7, [[...str('fib'), 0, 0], [...str('sum'), 0, 1]]),
        part(10, [body([], 0x20, 0, 0x41, 2, 0x48, 4, 0x40, 0x20, 0, 0x0f, 0x0b, 0x20, 0, 0x41, 1, 0x6b, 0x10, 0, 0x20, 0, 0x41, 2, 0x6b, 0x10, 0, 0x6a),
          body([[1, L]], 3, 0x40, 0x20, 1, 0x20, 0, 0xac, 0x7c, 0x21, 1, 0x20, 0, 0x41, 1, 0x6b, 0x22, 0, 0x0d, 0, 0x0b, 0x20, 1)]));
      print(x.fib(20), x.sum(100000), typeof x.sum(1), x.fib.name, x.fib.length, Object.isFrozen(x));";
    assert_eq!(out(code), "6765 5000050000 bigint 0 1 true");
}

#[test]
fn memory_is_shared_with_scripts() {
    // store8, load8_u, grow; a trap past the end; the old buffer is detached.
    let code = "const x = run({}, part(1, [[0x60, 2, I, I, 0], [0x60, 1, I, 1, I]]), part(3, [0, 1, 1]), part(5, [[1, 1, 3]]),
        part(7, [[...str('put'), 0, 0], [...str('get'), 0, 1], [...str('grow'), 0, 2], [...str('m'), 2, 0]]),
        part(10, [body([], 0x20, 0, 0x20, 1, 0x3a, 0, 0), body([], 0x20, 0, 0x2d, 0, 0), body([], 0x20, 0, 0x40, 0)]),
        part(11, [[0, 0x41, 8, 0x0b, ...str('hi')]]));
      const b = x.m.buffer, u = new Uint8Array(b);
      x.put(3, 300); u[4] = 9;
      print(u[3], x.get(4), u[8], u[9], b.byteLength);
      print(x.grow(1), b.byteLength, x.m.buffer.byteLength, new Uint8Array(x.m.buffer)[3], x.grow(5));
      print(name(() => x.get(131072)), name(() => x.m.grow(9)), name(() => structuredCloneless()), name(() => x.m.buffer.transfer()));";
    assert_eq!(out(code), "44 9 104 105 65536\n1 0 131072 44 -1\nRuntimeError RangeError ReferenceError TypeError");
}

#[test]
fn functions_go_both_ways() {
    // An imported function, a table, an indirect call of the right and of the wrong type.
    let code = "const log = [];
      const x = run({ a: { f: (n) => { log.push(n); return n * 2.5; }, t: new WebAssembly.Table({ initial: 3, element: 'anyfunc' }) } },
        part(1, [[0x60, 1, I, 1, I], [0x60, 0, 0]]), part(2, [[...str('a'), ...str('f'), 0, 0]]), part(3, [0, 1]), part(4, [[R, 0, 3]]),
        part(7, [[...str('via'), 0, 1], [...str('t'), 1, 0], [...str('f'), 0, 0]]), part(9, [[0, 0x41, 0, 0x0b, ...vec([0, 2])]]),
        part(10, [body([], 0x41, 7, 0x20, 0, 0x11, 0, 0), body([], 0)]));
      print(x.via(0), log.join(), name(() => x.via(1)), name(() => x.via(2)), name(() => x.via(9)));
      print(x.t.get(0) === x.f, x.t.get(2), x.t.length, name(() => x.t.set(0, () => 1)), x.t.grow(2), x.t.length);";
    assert_eq!(out(code), "17 7 RuntimeError RuntimeError RuntimeError\ntrue null 3 TypeError 3 5");
}

#[test]
fn bad_modules_are_refused() {
    let code = "const t = part(1, [[0x60, 0, 1, I]]);
      const f = (...c) => WebAssembly.validate(make(t, part(3, [0]), part(10, [body([], ...c)])));
      print(f(0x41, 1), f(), f(0x42, 1), f(0x41, 1, 0x41, 1), f(0x20, 0), f(0x0c, 5), f(0), f(0x10, 9), f(0xff));
      print(WebAssembly.validate(new Uint8Array(3)), name(() => new WebAssembly.Module(new Uint8Array([0, 97]))), name(() => new WebAssembly.Module({})),
        name(() => run({}, part(1, [[0x60, 0, 0]]), part(2, [[...str('a'), ...str('f'), 0, 0]]))),
        name(() => run({ a: {} }, part(1, [[0x60, 0, 0]]), part(2, [[...str('a'), ...str('f'), 0, 0]]))));";
    assert_eq!(out(code), "true false false false false false true false false\nfalse CompileError TypeError TypeError LinkError");
}

#[test]
fn deep_calls_and_wrong_numbers_stop_cleanly() {
    let code = "const x = run({}, part(1, [[0x60, 0, 0], [0x60, 2, I, I, 1, I], [0x60, 1, D, 1, I]]), part(3, [0, 1, 2]),
        part(7, [[...str('deep'), 0, 0], [...str('div'), 0, 1], [...str('whole'), 0, 2]]),
        part(10, [body([], 0x10, 0), body([], 0x20, 0, 0x20, 1, 0x6d), body([], 0x20, 0, 0xaa)]));
      const why = (f) => { try { return f(); } catch (e) { return e.name + ': ' + e.message; } };
      print(why(x.deep)); print(x.div(-7, 2), why(() => x.div(1, 0)), '/', why(() => x.div(-2147483648, -1)));
      print(x.whole(-2.9), why(() => x.whole(NaN)), '/', why(() => x.whole(3e9)));";
    assert_eq!(
        out(code),
        "RangeError: Maximum call stack size exceeded\n-3 RuntimeError: integer divide by zero / RuntimeError: integer overflow\n-2 RuntimeError: invalid conversion to integer / RuntimeError: integer overflow"
    );
}

#[test]
fn references_survive_the_collector() {
    // `keep(v, n)` holds an object only on its own stack while the imported function makes a lot of garbage.
    let code = "let made = 0;
      const junk = () => { for (let i = 0; i < 20000; i++) made += [i, { i }].length; };
      const x = run({ a: { junk } }, part(1, [[0x60, 0, 0], [0x60, 2, X, I, 1, X]]), part(2, [[...str('a'), ...str('junk'), 0, 0]]), part(3, [1]),
        part(7, [[...str('keep'), 0, 1]]),
        part(10, [body([], 3, 0x40, 0x10, 0, 0x20, 1, 0x41, 1, 0x6b, 0x22, 1, 0x0d, 0, 0x0b, 0x20, 0)]));
      print(x.keep({ name: 'kept' }, 100).name, x.keep('text', 1), x.keep(undefined, 1), x.keep(null, 1), x.keep(1.5, 1), x.keep(true, 1), made);";
    assert_eq!(out(code), "kept text undefined null 1.5 true 4200000");
}

#[test]
fn promises_and_several_results() {
    let code = "const bytes = make(part(1, [[0x60, 2, I, I, 2, I, I]]), part(3, [0]), part(7, [[...str('swap'), 0, 0]]), part(10, [body([], 0x20, 1, 0x20, 0)]));
      WebAssembly.instantiate(bytes).then(({ instance, module }) => print(instance.exports.swap(1, 2).join(), WebAssembly.Module.exports(module)[0].kind));
      WebAssembly.compile(new Uint8Array(1)).catch((e) => print(e instanceof WebAssembly.CompileError, e instanceof Error));
      const g = new WebAssembly.Global({ value: 'i64', mutable: true }, 5n); g.value = -1n; print(g.value, Object.prototype.toString.call(g));";
    assert_eq!(out(code), "-1 [object WebAssembly.Global]\ntrue true\n2,1 function");
}

#[test]
fn vectors_go_through_calls() {
    // `add` takes and gives vectors; `go(n)`: the sum of a vector kept in a local and the one `add` gives, its last lane.
    let code = "const V = 0x7b, lanes = [1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0];
      const parts = [part(1, [[0x60, 2, V, V, 1, V], [0x60, 1, I, 1, I]]), part(3, [0, 1]), part(5, [[0, 1]]),
        part(7, [[...str('add'), 0, 0], [...str('go'), 0, 1]]),
        part(10, [body([[1, V]], 0x20, 0, 0x20, 1, 0xfd, 0xae, 1),
          body([[1, V]], 0xfd, 12, ...lanes, 0x21, 1, 0x20, 1, 0x20, 0, 0xfd, 17, 0x20, 1, 0x10, 0, 0xfd, 0xae, 1, 0xfd, 27, 3)])];
      const x = run({}, ...parts);
      print(x.go(10), name(() => x.add(1, 2)));";
    assert_eq!(out(code), "18 TypeError");
}

#[test]
fn exceptions_are_thrown_and_caught() {
    // The new form (`try_table`), the old one (`try` … `catch_all`, `rethrow`), and what reaches the scripts.
    let code = "const x = run({ a: { f() { throw new RangeError('js'); } } },
        part(1, [[0x60, 1, I, 0], [0x60, 0, 1, I], [0x60, 0, 0]]), part(2, [[...str('a'), ...str('f'), 0, 2]]), part(3, [1, 1, 1, 1, 1]), part(13, [[0, 0]]),
        part(7, [[...str('own'), 0, 1], [...str('all'), 0, 2], [...str('again'), 0, 3], [...str('out'), 0, 4], [...str('deep'), 0, 5], [...str('t'), 4, 0]]),
        part(10, [body([], 2, I, 0x1f, 0x40, 1, 0, 0, 0, 0x41, 42, 8, 0, 0x0b, 0x41, 1, 0x0b),
          body([], 6, I, 0x10, 0, 0x41, 1, 0x19, 0x41, 2, 0x0b),
          body([], 6, 0x40, 0x10, 0, 0x19, 9, 0, 0x0b, 0x41, 5),
          body([], 0x41, 7, 8, 0),
          body([], 6, I, 0x10, 4, 7, 0, 0x41, 1, 0x6a, 0x0b)]));
      const why = (f) => { try { return f(); } catch (e) { return e; } };
      const e = why(x.out);
      print(x.own(), x.all(), why(x.again).message, e instanceof WebAssembly.Exception, e.is(x.t), e.getArg(x.t, 0), x.deep());";
    assert_eq!(out(code), "42 2 js true true 7 8");
}
