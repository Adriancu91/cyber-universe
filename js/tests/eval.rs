//! Small programs run end to end: the printed output must match.

use cyber_js::{Engine, Host, JsError, Limits};

#[derive(Default)]
struct Out(String);
impl Host for Out {
    fn print(&mut self, t: &str) {
        self.0.push_str(t);
        self.0.push('\n');
    }
}

fn run(src: &str) -> String {
    let mut e = Engine::new(Out::default(), Limits::default());
    if let Err(err) = e.eval_script(src, "t.js") {
        return format!("ERR {err:?}");
    }
    e.host().0.trim_end().to_string()
}

#[test]
fn arithmetic_and_strings() {
    assert_eq!(run("print(1 + 2 * 3, '5' * 2, 'a' + 1, 7 % 3, 2 ** 10)"), "7 10 a1 1 1024");
    assert_eq!(run("print(0.1 + 0.2, 1e21, 123456789012, -0)"), "0.30000000000000004 1e+21 123456789012 0");
}

#[test]
fn functions_closures_and_this() {
    assert_eq!(run("function mk(){ var n = 0; return function(){ return ++n; }; } var c = mk(); c(); print(c())"), "2");
    assert_eq!(run("var o = { v: 3, f() { return this.v; } }; print(o.f(), (() => typeof this)())"), "3 object");
}

#[test]
fn exceptions_and_finally() {
    assert_eq!(run("var s = ''; try { try { throw 1 } finally { s += 'f' } } catch (e) { s += e } print(s)"), "f1");
    assert_eq!(run("function f(){ try { return 1 } finally { print('fin') } } print(f())"), "fin\n1");
    assert_eq!(run("var n = 0; do { try { n++; break; } finally { continue; } } while (n < 2); print(n)"), "2");
}

#[test]
fn destructuring_and_loops() {
    assert_eq!(run("var [a, , b = 4, ...r] = [1, 2, undefined, 5, 6]; print(a, b, r.length)"), "1 4 2");
    assert_eq!(run("var {x, y: {z} = {z: 9}, ...rest} = {x: 1, q: 2}; print(x, z, rest.q)"), "1 9 2");
    assert_eq!(run("var fs = []; for (let i = 0; i < 3; i++) fs.push(() => i); print(fs.map(f => f()).join())"), "0,1,2");
    assert_eq!(run("var s = ''; for (const k in {a: 1, b: 2}) s += k; for (const v of [3, 4]) s += v; print(s)"), "ab34");
}

#[test]
fn errors_are_clean() {
    match Engine::new(Out::default(), Limits::default()).eval_script("null.x", "t.js") {
        Err(JsError::Thrown { name, .. }) => assert_eq!(name, "TypeError"),
        other => panic!("{other:?}"),
    }
    let limits = Limits { max_steps: 10_000, ..Limits::default() };
    assert_eq!(Engine::new(Out::default(), limits).eval_script("for(;;){}", "t.js"), Err(JsError::StepBudget));
    match Engine::new(Out::default(), Limits::default()).eval_script("function f(){ return f() } f()", "t.js") {
        Err(JsError::Thrown { name, .. }) => assert_eq!(name, "RangeError"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn references_and_function_names() {
    // The reference is resolved before the right-hand side (with / eval / delete).
    assert_eq!(run("var x = 3; var r = (function(){ x *= (eval('var x = 2'), 4); return x; })(); print(r, x)"), "2 12");
    assert_eq!(run("this.p = 3; var o = {p: 'c'}; var r; with (o) { delete p; r = p; } print(r)"), "3");
    assert_eq!(run("var o = {a: 1}; with (o) { a ||= 5; a &&= 6; } print(o.a, typeof a)"), "6 undefined");
    // A named function expression sees its own (read-only) name.
    assert_eq!(run("var g = function h(){ return h; }; print(g() === g, typeof h)"), "true undefined");
    assert_eq!(run("'use strict'; var r; try { (function f(){ f = 1; })(); } catch (e) { r = e.name } print(r)"), "TypeError");
}

#[test]
fn proper_tail_calls() {
    // Strict tail calls do not grow the frame stack.
    assert_eq!(run("'use strict'; function f(n){ if (n === 0) return 'ok'; return f(n - 1); } print(f(200000))"), "ok");
    assert_eq!(run("'use strict'; function f(n){ return n === 0 ? 'ok' : (0, f(n - 1)); } print(f(200000))"), "ok");
}

#[test]
fn declaration_instantiation_checks() {
    // A sloppy eval `var` may not hoist over a lexical binding; simple catch parameters are exempt.
    assert_eq!(run("var r; function f(){ let x; try { eval('var x'); } catch (e) { r = e.name } } f(); print(r)"), "SyntaxError");
    assert_eq!(run("try { throw 1 } catch (e) { eval('var e = 2'); } print(typeof e)"), "undefined");
    // Global vars and functions created by eval are configurable.
    assert_eq!(run("eval('var q = 1'); print(Object.getOwnPropertyDescriptor(this, 'q').configurable)"), "true");
    // Parameter expressions: TDZ, and the body has its own variable environment.
    assert_eq!(run("var r; function f(a = b, b){} try { f() } catch (e) { r = e.name } print(r)"), "ReferenceError");
    assert_eq!(run("var x = 'out'; var p; function f(_ = p = function(){ return x }){ var x = 'in'; } f(); print(p())"), "out");
}

#[test]
fn annex_b_block_functions_and_super() {
    // B.3.3: block functions in sloppy eval / global code / switch cases also set the var binding.
    assert_eq!(run("(function(){ eval('{ function f() { return 1 } }'); print(typeof f) })()"), "function");
    assert_eq!(run("switch (1) { case 1: function g() {} } print(typeof g)"), "function");
    assert_eq!(run("(function(f){ { function f() {} } print(typeof f) })(5)"), "number");
    // B.3.5: for (var x = init in obj).
    assert_eq!(run("for (var a = 7 in {}); print(a)"), "7");
    // super[key]: the home object's prototype is read before the key is converted.
    assert_eq!(run("var p = {v: 1}; var o = { __proto__: p, m() { super.v += 1; return [this.v, p.v] } }; print(o.m())"), "2,1");
}

#[test]
fn bigint_operators() {
    assert_eq!(run("print(7n / 2n, -7n / 2n, -7n % 2n, 2n ** 64n, -5n >> 1n, 1n << 70n)"), "3 -3 -1 18446744073709551616 -3 1180591620717411303424");
    assert_eq!(run("print(-5n & 3n, -5n | 3n, -5n ^ 3n, ~5n, Object(2n) * 3n, (255n).toString(16))"), "3 -5 -8 -6 6 ff");
    // Exact comparisons with Numbers and strings (StringToBigInt).
    assert_eq!(run("print(2n ** 64n == 18446744073709551616, 900719925474099102n == '900719925474099101', 1n > '0.', 1n < 1.5, -2n < -1.5)"), "true false false true true");
    assert_eq!(run("try { 1n / 0n } catch (e) { print(e.name) } try { 1n >>> 0n } catch (e) { print(e.name) }"), "RangeError\nTypeError");
}

#[test]
fn using_declarations() {
    let r = "var log = []; function R(n) { return { [Symbol.dispose]() { log.push(n) } } }";
    assert_eq!(run(&format!("{r} {{ using a = R(1), b = R(2); log.push(0) }} print(log)")), "0,2,1");
    assert_eq!(run(&format!("{r} function f() {{ using a = R(1); {{ using b = R(2); return 3 }} }} print(f(), log)")), "3 2,1");
    assert_eq!(run(&format!("{r} for (using x of [R(1), R(2)]) log.push(0); print(log)")), "0,1,0,2");
    assert_eq!(run("try { { using a = { [Symbol.dispose]() { throw 1 } }; throw 2 } } catch (e) { print(e.name, e.error, e.suppressed) }"), "SuppressedError 1 2");
    assert_eq!(run("try { { using a = 1 } } catch (e) { print(e.name) }"), "TypeError");
    // `(x) = function () {}` is not a NamedEvaluation.
    assert_eq!(run("var f; (f) = function () {}; print('[' + f.name + ']')"), "[]");
}

#[test]
fn classes() {
    let src = r#"
class A { constructor(x){ this.x = x; } get y(){ return this.x+1; } static s(){ return 's'; } m(){ return 'm'+this.x; } }
class B extends A { z = 5; #p = 7; constructor(){ super(10); } m(){ return super.m() + '!' + this.#p; }
  static t(){ return super.s(); } get #q(){ return this.#p*2 } q(){ return this.#q } static { this.st = 1; }
  static has(o){ return #p in o; } }
var b = new B();
print(b.x, b.y, b.m(), B.t(), b.z, b.q(), B.st, A.name, B.name, B.has(b), B.has({}));
class C extends B {}
print(new C().m());
try { A() } catch (e) { print(e.constructor.name) }
try { class D extends B { constructor(){} } new D() } catch (e) { print(e.constructor.name) }
var E = class { static [Symbol.iterator] = 3; ['a'+'b']() { return 1 } f = function(){}; };
print(E.name, new E().ab(), E[Symbol.iterator], new E().f.name);
"#;
    assert_eq!(run(src), "10 11 m10!7 s 5 14 1 A B true false\nm10!7\nTypeError\nReferenceError\nE 1 3 f");
}

#[test]
fn generators() {
    let src = r#"
function* g(a){ var x = yield a; try { yield x*2; yield 99; } finally { print('fin'); } return 'end'; }
var it = g(5);
print(it.next().value, it.next(3).value, it.return(7).value, it.next().done);
function* d(){ var r = yield* g(1); print('r', r); yield 'last'; }
var out=[]; for (var v of d()) out.push(v); print(out.join(','));
var it2 = g(1); it2.next(); try { it2.throw(new Error('x')) } catch(e){ print('caught', e.message) }
class K { *m(){ yield this.v } constructor(){ this.v=4 } } print(new K().m().next().value);
var GF = Object.getPrototypeOf(g).constructor; print([...new GF('a', 'yield a; yield a+1')(10)].join());
"#;
    assert_eq!(run(src), "fin\n5 6 7 true\nfin\nr end\n1,NaN,99,last\ncaught x\n4\n10,11");
}

fn run_jobs(src: &str) -> String {
    let mut e = Engine::new(Out::default(), Limits::default());
    if let Err(err) = e.eval_script(src, "t.js").and_then(|_| e.run_jobs()) {
        return format!("ERR {err:?}");
    }
    e.host().0.trim_end().to_string()
}

#[test]
fn promises_and_async() {
    let src = r#"
var log = [];
async function f(x){ log.push('f1'); var y = await x; log.push('f2:'+y); return y*2; }
f(3).then(v => log.push('then:'+v));
log.push('sync');
(async () => { try { await Promise.reject(new Error('boom')) } catch(e) { log.push('caught '+e.message) } })();
Promise.all([1, Promise.resolve(2)]).then(a => log.push('all:'+a));
Promise.any([Promise.reject(1)]).catch(e => log.push('any:'+e.constructor.name+e.errors));
new Promise((res, rej) => rej('x')).finally(() => log.push('fin')).catch(e => log.push('c:'+e));
Promise.resolve().then(()=>0).then(()=>0).then(()=>0).then(()=>0).then(() => print(log.join(' ')));
"#;
    assert_eq!(run_jobs(src), "f1 sync f2:3 caught boom fin then:6 all:1,2 any:AggregateError1 c:x");
}

#[test]
fn async_generators_and_for_await() {
    let src = r#"
var log = [];
async function* g(){ try { var x = yield 1; log.push('x'+x); yield Promise.resolve(2); yield* [3, 4]; yield* inner(); } finally { log.push('fin'); } return 9; }
async function* inner(){ yield 'i1'; await null; yield 'i2'; }
(async () => {
  for await (var v of g()) log.push(v);
  var it = g();
  var r = await it.next(); log.push('n'+r.value);
  r = await it.return(5); log.push('r'+r.value+r.done);
  for await (var w of [Promise.resolve('a'), 'b']) { log.push(w); if (w === 'a') continue; break; }
  try { for await (var z of g()) { throw new Error('t') } } catch (e) { log.push('c'+e.message) }
  print(log.join(' '));
})();
"#;
    assert_eq!(run_jobs(src), "1 xundefined 2 3 4 i1 i2 fin n1 fin r5true a b fin ct");
}

#[test]
fn keyed_collections() {
    let src = r#"
var m = new Map([[1, 'a'], [NaN, 'n']]); m.set(-0, 'z');
var ks = []; for (var [k, v] of m) { ks.push(k + v); if (k === 1) m.set('late', 'l'); }
print(ks.join(), m.size, m.get(NaN), m.has(0), m.delete(1), m.size);
var s = new Set([1, 2, 2, 3]); print(s.size, [...s.union(new Set([4]))].join(), [...s.intersection(new Set([2, 9]))].join(), s.isSubsetOf(new Set([1, 2, 3, 4])));
var wm = new WeakMap(), key = {}; wm.set(key, 5); print(wm.get(key), wm.has({}));
try { wm.set(1, 2) } catch (e) { print(e.constructor.name) }
print(Object.prototype.toString.call(m.entries()), Map.groupBy([1, 2, 3], x => x % 2).get(1).join());
"#;
    assert_eq!(run(src), "1a,NaNn,0z,latel 4 n true true 3\n3 1,2,3,4 2 true\n5 false\nTypeError\n[object Map Iterator] 1,3");
}

#[test]
fn array_rest() {
    let src = r#"
var a = [1, [2, [3, [4]]], 5];
print(a.flat().length, a.flat(Infinity).join(), [1,2,3].flatMap(x => [x, x*2]).join(), [1,2,3,4].reduceRight((s, x) => s + x, ''));
print([1,2,3,4,5].copyWithin(0, 3).join(), [3,1,2].toSorted().join(), [1,2,3].toReversed().join(), [1,2,3].with(-1, 9).join(), [1,2,3].toSpliced(1, 1, 'x', 'y').join());
print([1,2,3].findLast(x => x < 3), [1,2,3].findLastIndex(x => x > 5), [1,2,3].at(-1), Array.from({length: 2, 0: 'a', 1: 'b'}).join(), Array.of(7, 8).length);
class MyArr extends Array {} print(new MyArr(1,2,3).map(x => x).constructor === MyArr);
"#;
    assert_eq!(run(src), "4 1,2,3,4,5 1,2,2,4,3,6 4321\n4,5,3,4,5 1,2,3 3,2,1 1,2,9 1,x,y,3\n2 -1 3 a,b 2\ntrue");
}

#[test]
fn json() {
    let src = r#"
var o = JSON.parse('{"a": [1, 2.5e1, "x\\u0041"], "b": {"c": null, "d": true}}', function (k, v) { return k === 'd' ? undefined : v; });
print(o.a[1], o.a[2], 'd' in o.b, JSON.stringify(o));
print(JSON.stringify({a: [1, {}], b: undefined, c: function(){}}, null, 2));
print(JSON.stringify('\ud800'), JSON.stringify({x: 1, y: 2}, ['y']), JSON.stringify(1 === 0));
try { var c = {}; c.c = c; JSON.stringify(c) } catch (e) { print(e.constructor.name) }
try { JSON.parse('{a:1}') } catch (e) { print(e.constructor.name) }
"#;
    assert_eq!(run(src), "25 xA false {\"a\":[1,25,\"xA\"],\"b\":{\"c\":null}}\n{\n  \"a\": [\n    1,\n    {}\n  ]\n}\n\"\\ud800\" {\"y\":2} false\nTypeError\nSyntaxError");
}

#[test]
fn bigint_function() {
    assert_eq!(run("print(BigInt(10) + 1n, BigInt('0x10'), BigInt.asIntN(8, 255n), BigInt.asUintN(8, -1n), BigInt.asIntN(64, -5n)); try { BigInt(1.5) } catch (e) { print(e.constructor.name) }"), "11 16 -1 255 -5\nRangeError");
}

#[test]
fn binary_data() {
    assert_eq!(run("var a = new Uint8Array([1, 2, 300]); a[1] = -1; print(a.join(), a.length, a.byteLength)"), "1,255,44 3 3");
    assert_eq!(run("var b = new ArrayBuffer(8); var d = new DataView(b); d.setFloat64(0, 1.5); print(new Uint8Array(b)[0], d.getFloat64(0))"), "63 1.5");
    assert_eq!(run("var c = new Uint8ClampedArray([1.5, 2.5, -3, 999]); print(c.join())"), "2,2,0,255");
    assert_eq!(run("var f = new Float16Array([1/3, 65520, 0.1]); print(f[0], f[1], f[2])"), "0.333251953125 Infinity 0.0999755859375");
    assert_eq!(run("var r = new ArrayBuffer(4, {maxByteLength: 8}); var t = new Int16Array(r); r.resize(8); print(t.length, Object.isFrozen(Object.freeze(new Int8Array(0))))"), "4 true");
    assert_eq!(run("var x = new BigInt64Array([-1n]); print(new BigUint64Array(x.buffer)[0], [...new Int8Array([3, 1, 2]).sort()].join())"), "18446744073709551615 1,2,3");
}

#[test]
fn names_found_at_run_time() {
    // Functions that mention each other before both exist, and names made by a sloppy direct eval anywhere in the
    // parameters or patterns: never mistaken for globals.
    assert_eq!(run("var f = 'global'; (function () { function a() { return f; } function f() { return 7; } print(a()()); })()"), "7");
    assert_eq!(run("var x = 'out'; (function (...[_ = eval('var x = \"in\"')]) { print(x); })()"), "in");
    assert_eq!(run("var x = 'out'; (function ({[eval('var x = \"in\"')]: y}) { print(x); })({})"), "in");
    // A remembered place of a global: deleted, replaced by an accessor, hidden by a later `let`.
    assert_eq!(run("g = 1; function r() { return typeof g === 'undefined' ? 'none' : g; } var s = r() + ',' + r(); delete g; s += ',' + r(); Object.defineProperty(this, 'g', {get() { return 5; }}); print(s, r())"), "1,1,none 5");
}

#[test]
fn function_source_text() {
    assert_eq!(run("print((function  f ( a ) { return a }) + '|' + (class A { static m(){} }).m + '|' + (class  B{}) + '|' + (x=>x) + '|' + parseInt)"), "function  f ( a ) { return a }|m(){}|class  B{}|x=>x|function parseInt() { [native code] }");
}

#[test]
fn normalization_and_json_source() {
    assert_eq!(run("print('\\u0041\\u030a'.normalize() === '\\u00c5', '\\ufb01'.normalize('NFKC'), 'o\\u0308'.localeCompare('\\u00f6'))"), "true fi 0");
    assert_eq!(run("JSON.parse('[1.0, {\"a\": 2e1}]', function (k, v, c) { if (c.source) print(k, c.source); return v; })"), "0 1.0\na 2e1");
}

#[test]
fn lone_surrogates_in_source_text() {
    assert_eq!(run("print(eval('\"\\ud800\"').charCodeAt(0).toString(16), eval('/\\ud801/').source.charCodeAt(0).toString(16), eval('`\\udfff`').length, Function('return \"\\ud800\"')().length)"), "d800 d801 1 1");
    assert_eq!(run("print(String(eval('(function () { /*\\ud802*/ })')).indexOf('\\ud802'))"), "16");
}

#[test]
fn auto_accessors() {
    assert_eq!(run("var n = 0; class A { accessor x = 5; static accessor y = 7; accessor #p = 1; accessor [(n++, 'k')] = 9; p() { return this.#p += 2; } } var a = new A(); a.x++; A.y += 1; print(a.x, A.y, a.p(), a.k, n, Object.keys(a).length)"), "6 8 3 9 1 0");
}

#[test]
fn long_strings_built_in_pieces() {
    // A million joins, then read, compared, and thrown away (their tree is as deep as they are many).
    assert_eq!(run("var s = ''; for (var i = 0; i < 300000; i++) s += 'ab'; var t = ''; for (var i = 0; i < 300000; i++) t = 'ab' + t; print(s.length, s[5], s === t, s.slice(-3)); s = t = null"), "600000 b true bab");
    assert_eq!(run("var s = 'x'; try { for (;;) s += s; } catch (e) { print(e.name, s.length) }"), "RangeError 268435456");
}

#[test]
fn environments_given_back() {
    // Closures keep their own variables although the calls around them use the same memory again.
    assert_eq!(run("function mk(i) { return () => i; } function plain(a, b) { let c = a + b; { let d = c * 2; c = d; } return c; } var fs = []; for (let i = 0; i < 5; i++) { fs.push(mk(i)); plain(i, i); fs.push(() => i); } print(fs.map(f => f()).join(), plain(1, 2))"), "0,0,1,1,2,2,3,3,4,4 6");
    assert_eq!(run("function* g(n) { for (let i = 0; i < n; i++) { let sq = i * i; yield sq; } } function f(n) { let s = 0; for (const v of g(n)) { const w = v + 1; s += w; } return s; } print(f(4), f(5), [...g(3)].join())"), "18 35 0,1,4");
    assert_eq!(run("function r(n) { try { let x = n; if (n === 0) throw 'z'; return r(n - 1) + x; } catch (e) { let y = n; return y + (e === 'z' ? 100 : 0); } } print(r(5), r(3))"), "115 106");
    assert_eq!(run("function f(a) { return g(a, a * 2); } function g(a, b) { let t = 0; for (let i = a; i < b; i++) t += i; return t; } var k = 0; for (var i = 0; i < 50; i++) k += f(i); print(k)"), "60025");
}

#[test]
fn maps_and_sets_by_value() {
    assert_eq!(run("var m = new Map([[NaN, 1], [0, 2], ['a', 3], [1n, 4]]); for (var i = 0; i < 1000; i++) m.set('k' + i, i); for (var i = 0; i < 1000; i += 2) m.delete('k' + i); print(m.get(NaN), m.get(-0), m.get('a'), m.get(1n), m.size, m.get('k7'), m.has('k8'), [...m.keys()][5])"), "1 2 3 4 504 7 false k3");
    assert_eq!(run("var s = new Set([1, 2, 3]); var out = []; for (const v of s) { out.push(v); if (v === 2) { s.delete(3); s.add(4); s.add(3); } } print(out.join(), [...s.union(new Set([9, 1]))].join())"), "1,2,4,3 1,2,4,3,9");
    assert_eq!(run("var o = {}; for (var i = 0; i < 100; i++) o['p' + i] = i; for (var i = 0; i < 90; i++) delete o['p' + i]; o.p5 = 'x'; print(Object.keys(o).join(), o.p95)"), "p90,p91,p92,p93,p94,p95,p96,p97,p98,p99,p5 95");
}

#[test]
fn getters_called_like_functions() {
    assert_eq!(run("class A { get v() { return this.w * 2; } get bad() { throw new Error('b'); } } var a = new A(); a.w = 4; var r; try { a.bad; } catch (e) { r = e.message; } print(a.v + a.v, r, ({ get x() { return () => 3; } }).x())"), "16 b 3");
}

#[test]
fn collections_made_shorter_while_walked() {
    // A queue: entries added and removed for ever take no more room, and walks under way go on where they were.
    assert_eq!(run("var m = new Map(); for (var i = 0; i < 300000; i++) { m.set(i, i); if (i >= 10) m.delete(m.keys().next().value); } print(m.size, [...m.keys()][0], m.get(299999))"), "10 299990 299999");
    assert_eq!(run("var s = new Set(); for (var i = 0; i < 200; i++) s.add(i); var it = s.values(); for (var i = 0; i < 100; i++) it.next(); for (var i = 0; i < 150; i++) s.delete(i); s.add('new'); print(it.next().value, [...it].length, [...it].length); s.clear(); s.add(1); print([...s].join(), s.size)"), "150 50 0\n1 1");
    assert_eq!(run("var s = new Set([1, 2, 3]), it = s.values(), out = [it.next().value]; s.clear(); s.add(1); s.add(5); for (const v of it) out.push(v); print(out.join())"), "1,1,5");
}

#[test]
fn the_number_of_arguments_alone() {
    let s = "'use strict';";
    assert_eq!(run(&format!("{s} function f(a){{ return arguments.length < 2 ? -arguments.length - 1 : a }} print(f(), f(7), f(7, 8), f.apply(null, [1, 2, 3]), Reflect.apply(f, 0, []))")), "-1 -2 7 1 -1");
    assert_eq!(run(&format!("{s} class A {{ constructor(){{ this.n = arguments.length + 0 }} m(x = 1){{ return Number(arguments.length) }} }} print(new A(1, 2).n, new A().m(1, 2, 3), new (class extends A {{}})(1).n)")), "2 3 1");
    // Anything else keeps the object: writes, arrows, eval, sloppy code.
    assert_eq!(run(&format!("{s} function f(){{ arguments.length = 9; return arguments.length + 0 }} print(f(1))")), "9");
    assert_eq!(run(&format!("{s} function f(){{ return (() => arguments.length + 0)(1, 2) }} print(f(1))")), "1");
    assert_eq!(run(&format!("{s} function f(){{ eval('arguments.length = 4'); return arguments.length + 0 }} print(f(1))")), "4");
    assert_eq!(run("function f(){ arguments.length = 5; return arguments.length + 0 } print(f(1))"), "5");
    assert_eq!(run(&format!("{s} function* g(){{ yield arguments.length + 0 }} print(g(1, 2).next().value)")), "2");
}

/// What is held only weakly goes away with the garbage; the values of a WeakMap live as long as their keys.
#[test]
fn weak_references_let_go() {
    let mut e = Engine::new(Out(String::new()), Limits::default());
    e.enable_test262_host();
    e.eval_script(
        "const wm = new WeakMap(), ws = new WeakSet(), refs = [], live = {};\
         const fr = new FinalizationRegistry((h) => print('gone', h));\
         (() => { for (let i = 0; i < 1000; i++) { const k = { i }; wm.set(k, { k }); ws.add(k); if (i % 500 === 0) { refs.push(new WeakRef(k)); fr.register(k, i); } } })();\
         refs.push(new WeakRef(live)); let last = live; for (let i = 0; i < 100; i++) { const n = {}; wm.set(last, n); last = n; } last = null;\
         const seen = () => refs.map((r) => typeof r.deref()).join();",
        "a",
    )
    .unwrap();
    // As long as the same work goes on, what was made or read through a WeakRef stays.
    e.eval_script("$262.gc(); print(seen());", "b").unwrap();
    e.new_task();
    e.eval_script("$262.gc(); let n = 0; for (let x = live; x; x = wm.get(x)) n++; print(seen(), n);", "c").unwrap();
    e.run_jobs().unwrap();
    assert_eq!(e.host().0.lines().collect::<Vec<_>>(), ["object,object,object", "undefined,undefined,object 101", "gone 0", "gone 500"]);
}

/// A chain that is cut does nothing of what comes after it, also when a call is what cuts it.
#[test]
fn optional_chains_are_cut_whole() {
    let src = "let n = 0, u; const o = { p: {}, z: null, f() { return { g: 1, h() { return this.g } } } }, k = () => { n++; return 'x' };
        print([u?.(1).g, u?.(1).g.h(), o.a?.(1).g, o.p.a?.(1).g(k()), o['a']?.(1)[k()], o.z?.x(k()).y, o.a?.b?.(1).c, o?.a?.(...[k()]).c.d].every(x => x === undefined), n, o.f?.().g, o.f?.().h(), o.f?.().h?.());
        try { (o.a?.(1)).g } catch (e) { print(e.name) }
        print(delete o.z?.x, delete o.p?.q, delete o?.f, 'f' in o, delete o.a?.(1).c, delete o.z?.[k()], n);";
    assert_eq!(run(src), "true 0 1 1 1\nTypeError\ntrue true true false true true 0");
}

/// The many ways in which pages write a date; the answers are those of the big browsers (the standard leaves them open).
#[test]
fn dates_written_in_other_ways() {
    let utc = "const t = (s) => { const d = new Date(s); return isNaN(d) ? 'nu' : d.toISOString().slice(0, 19); };";
    for (said, is) in [
        ("12/14/2026, 11:05:03 AM UTC", "2026-12-14T11:05:03"),
        ("12/14/2026 12:30 PM GMT", "2026-12-14T12:30:00"),
        ("Dec 14, 2026 10:00 GMT+0200", "2026-12-14T08:00:00"),
        ("2026-12-14 10:00:00Z", "2026-12-14T10:00:00"),
        ("2026-12-14 10:00:00.5 +02:30", "2026-12-14T07:30:00"),
        ("2026-12-14T10:00+0200", "2026-12-14T08:00:00"),
        ("14-Dec-2026 EST", "2026-12-14T05:00:00"),
        ("Mon (luni) Dec 14 2026 1:2:3 UTC", "2026-12-14T01:02:03"),
        ("1/5/75 UTC", "1975-01-05T00:00:00"),
        ("Thu, 01 Jan 0049 00:00:00 GMT", "0049-01-01T00:00:00"),
        ("Tue Feb 30 2026 UTC", "2026-03-02T00:00:00"),
        ("14.12.2026", "nu"),
        ("12/14/2026 at 10:20", "nu"),
        ("12/14/2026 13:00 PM", "nu"),
        ("Dec 14 2026 25:00", "nu"),
        ("2026-12-14T1:00", "nu"),
        ("2026-12-14T10:00 AM", "nu"),
        ("ieri", "nu"),
        ("", "nu"),
        ("((((", "nu"),
        ("99999999999999999999/1/1 1:1:1 +99999", "nu"),
        ("1 1 1 1 1 1 1", "nu"),
    ] {
        assert_eq!(run(&format!("{utc} print(t({said:?}))")), is, "{said}");
    }
}

/// What core-js looks for: these have to be whole, or it puts its own in their place.
#[test]
fn nothing_to_mend() {
    assert_eq!(run("const a = Object.defineProperty([0], 0, { get() { throw 1; } }); a.sort(); print('bine')"), "bine");
    assert_eq!(run("const b = new Set([1, 2, 3]); let c = 0; print(b.difference({ size: 10, has() { c++; b.clear(); return false; }, keys() {} }).size, c)"), "3 3");
}

#[test]
fn regexp_search_skips_and_shortcuts() {
    // Where a match may start (anchors, alternatives, repetitions, case, sticky, multiline) and the unchanged-prototype paths.
    assert_eq!(run("print(/^b/.test('ab'), /^b/m.test('a\\nb'), /x|^a/.exec('ba'), /c|^a/.exec('ab')[0], /a*b/.exec('xxb')[0])"), "false true null a b");
    assert_eq!(run("print(/K/i.test('\\u212a'), /K/iu.test('\\u212a'), /[^a]/.exec('aaé')[0], /\\s*,/.exec('a ,')[0].length)"), "false true é 2");
    assert_eq!(run("var r = /b/y; r.lastIndex = 1; print(r.test('ab'), r.lastIndex, 'a-b-c'.replace(/-/g, '+'), 'x'.replace(/^/, '>'))"), "true 2 a+b+c >x");
    assert_eq!(run("var r = /a/g; print(r.flags, 'aXa'.replace(r, 'b')); Object.defineProperty(RegExp.prototype, 'global', { get() { return false; } }); print('aXa'.replace(/a/g, 'b'))"), "g bXb\nbXa");
    assert_eq!(run("var r = /a/; r.exec = function () { return null; }; print(r.test('a'), /a/.test('a')); RegExp.prototype.exec = function () { return { 0: 'z' }; }; print(/q/.test('a'))"), "false true\ntrue");
}

#[test]
fn texts_at_the_inline_edge() {
    // Texts kept in the header (up to 19 units) and the longer ones must compare, hash and join the same way.
    let src = r#"
        var out = [];
        for (var n = 15; n <= 26; n++) {
            var a = 'x'.repeat(n), b = '', c = 'x'.repeat(n - 1) + 'x', d = ('x'.repeat(n) + 'yz').slice(0, n);
            for (var i = 0; i < n; i++) b += 'x';
            var o = {}; o[a] = n; var m = new Map([[b, n]]);
            out.push(a === b && b === c && c === d && o[b] === n && o[c] === n && m.get(d) === n && a !== c + 'x' && (a + 'q').length === n + 1);
        }
        var u = 'ăîșțâ€😀'.repeat(3), v = 'ăîșțâ€😀' + 'ăîșțâ€😀' + 'ăîșțâ€😀';
        out.push(u === v, u.length, v.slice(0, 2) === 'ăî', { [u]: 1 }[v]);
        var big = 'ab'; for (var k = 0; k < 18; k++) big = big + big;
        out.push(big.length, big.slice(-3), big === 'ab'.repeat(1 << 18), '12' + '3' in { 123: 1 }, [9, 8][('1')]);
        print(out.join());
    "#;
    let yes = vec!["true"; 12].join(",");
    assert_eq!(run(src), format!("{yes},true,24,true,1,524288,bab,true,true,8"));
}

#[test]
fn descriptors_see_keys_added_to_object_prototype() {
    // `Object.defineProperty` remembers that `Object.prototype` has no descriptor keys; a key added later must count.
    let src = r#"
        var out = [], o = {};
        for (var i = 0; i < 3; i++) Object.defineProperty(o, 'a' + i, { value: i, enumerable: true });
        out.push(Object.keys(o).join(''));
        Object.prototype.enumerable = true;
        Object.defineProperty(o, 'b', { value: 1 });
        out.push(Object.keys(o).join(''));
        delete Object.prototype.enumerable;
        Object.defineProperty(o, 'c', { value: 2 });
        out.push(Object.keys(o).join(''));
        Object.prototype.get = function () { return 7; };
        try { Object.defineProperty(o, 'd', { value: 3 }); } catch (e) { out.push(e.name); }
        Object.defineProperty(o, 'e', {});
        out.push(o.e);
        delete Object.prototype.get;
        Object.defineProperty(o, 'f', { get: function () { return 8; } });
        out.push(o.f, Object.getOwnPropertyDescriptor(o, 'e').get !== undefined);
        print(out.join());
    "#;
    assert_eq!(run(src), "a0a1a2,a0a1a2b,a0a1a2b,TypeError,7,8,true");
}

#[test]
fn defining_changes_a_found_key_in_its_place() {
    // Part 278: a found key is changed where it is, a new one is put in once; small and big tables, with holes.
    let src = r#"
        var out = [];
        for (var n of [3, 12]) {
            var o = {};
            for (var i = 0; i < n; i++) o['k' + i] = i;
            delete o.k1;
            Object.defineProperty(o, 'k0', { get: function () { return 'g'; }, enumerable: false });
            Object.defineProperty(o, 'k2', { value: 'v', writable: false });
            Object.defineProperty(o, 'k1', { value: 'new', enumerable: true, configurable: true });
            Object.defineProperty(o, 'k1', { value: 'again' });
            out.push(Object.getOwnPropertyNames(o).join(''), Object.keys(o).join(''), o.k0, o.k1, o.k2);
            o.k2 = 'no';
            out.push(o.k2, JSON.stringify(Object.getOwnPropertyDescriptor(o, 'k1')));
            Object.preventExtensions(o);
            out.push(Reflect.defineProperty(o, 'z', { value: 1 }), Reflect.defineProperty(o, 'k1', { value: 'last' }), o.k1);
        }
        print(out.join('|'));
    "#;
    assert_eq!(
        run(src),
        "k0k2k1|k2k1|g|again|v|v|{\"value\":\"again\",\"writable\":false,\"enumerable\":true,\"configurable\":true}|false|true|last|\
         k0k2k3k4k5k6k7k8k9k10k11k1|k2k3k4k5k6k7k8k9k10k11k1|g|again|v|v|{\"value\":\"again\",\"writable\":false,\"enumerable\":true,\"configurable\":true}|false|true|last"
    );
}

#[test]
fn a_remembered_place_is_checked_by_its_letters() {
    // Part 282: the place remembered at `o.ab` is used only when the key there is `ab` (keys made elsewhere, of the same length).
    let src = r#"
        var k = (s) => s.split('').join('');
        var objs = [{}, {}, {}, {}, {}];
        objs[0][k('ab')] = 1;
        objs[1][k('ba')] = 'x'; objs[1][k('ab')] = 2;
        objs[2][k('ba')] = 'x';
        objs[3][k('ab')] = 4; delete objs[3][k('ab')]; objs[3][k('cd')] = 'y'; objs[3][k('ab')] = 5;
        objs[4] = Object.create(objs[1]); objs[4][k('ba')] = 'z';
        var out = [];
        for (var r = 0; r < 3; r++) for (var o of objs) out.push(o.ab);
        for (var o of objs) o.ab = 'w' + out.length;
        print(out.join(',') + '|' + objs.map((o) => o.ab + Object.keys(o).join('')).join(','));
    "#;
    assert_eq!(run(src), "1,2,,5,2,1,2,,5,2,1,2,,5,2|w15ab,w15baab,w15baab,w15cdab,w15baab");
}

#[test]
fn split_finds_every_separator() {
    // Part 283: the separator is looked for by its first unit, then compared whole.
    let src = r#"
        var out = [
            'a,b,,c'.split(','), 'aaa'.split('aa'), 'abab'.split('ab'), 'xabyabz'.split('ab'), 'ab'.split('abc'),
            'a\u00e9b\u00e9'.split('\u00e9'), 'one  two'.split('  '), 'aab'.split('ab'), 'abc'.split('c'), 'cab'.split('c'),
            'a-b-c'.split('-', 2), 'x'.split('x'), ''.split('a'),
        ];
        print(out.map((a) => a.length + ':' + a.join('/')).join(' '));
    "#;
    assert_eq!(run(src), "4:a/b//c 2:/a 3:// 3:x/y/z 1:ab 3:a/b/ 2:one/two 2:a/ 2:ab/ 2:/ab 2:a/b 2:/ 1:");
}

#[test]
fn split_by_a_regexp_directly() {
    // Part 284: with the engine's own RegExp and exec, @@split matches at each place directly; with a subclass, the steps as written.
    let src = r#"
        var show = (a) => a.length + ':' + a.map((x) => x === undefined ? 'U' : x).join('/');
        var out = [
            'a1b2c3'.split(/\d/), 'a1b2c3'.split(/(\d)/), 'abc'.split(/(?:)/), ''.split(/x/), ''.split(/(?:)/),
            'a,b;c'.split(/[,;]/, 2), '\ud83d\ude00x'.split(/(?:)/u), '\ud83d\ude00x'.split(/(?:)/).map((x) => x.length), 'test'.split(/(t)?e/),
            'xaybz'.split(/(a)|(b)/), 'AbAB'.split(/a/i), 'a b  c'.split(/ */), 'x\ny'.split(/^/m), 'aXbxc'.split(/x/iy),
        ].map(show);
        var calls = 0;
        class R extends RegExp { exec(s) { calls++; return super.exec(s); } }
        out.push(show('a-b-c'.split(new R('-'))), calls);
        var re = /-/g; re.lastIndex = 7;
        out.push(show('p-q'.split(re)), re.lastIndex);
        print(out.join(' '));
    "#;
    assert_eq!(
        run(src),
        "4:a/b/c/ 7:a/1/b/2/c/3/ 3:a/b/c 1: 0: 2:a/b 2:\u{1F600}/x 3:1/1/1 3:/t/st 7:x/a/U/y/U/b/z 3:/b/B 3:a/b/c 2:x\n/y 3:a/b/c 3:a/b/c 5 2:p/q 7"
    );
}

#[test]
fn own_keys_in_their_order() {
    // Part 287: without index keys the list is made at once; strings, then symbols, as they were put; with them, indices first.
    let src = r#"
        var s1 = Symbol('a'), s2 = Symbol('b'), out = [];
        var show = (o) => Reflect.ownKeys(o).map((k) => typeof k === 'symbol' ? k.description : k).join('');
        var o = { x: 1, [s1]: 1, y: 1 }; o[s2] = 1; o.z = 1; delete o.y;
        out.push(show(o), Object.keys(o).join(''));
        o[2] = 1; o[0] = 1; o['01'] = 1;
        out.push(show(o));
        delete o[2]; delete o[0];
        out.push(show(o));
        var big = {}; for (var i = 0; i < 12; i++) { big['k' + i] = i; if (i == 5) big[s1] = 1; }
        delete big.k3;
        out.push(show(big), JSON.stringify(Object.getOwnPropertyNames(big)).length);
        print(out.join('|'));
    "#;
    assert_eq!(run(src), "xzab|xz|02xz01ab|xz01ab|k0k1k2k4k5k6k7k8k9k10k11a|58");
}

#[test]
fn array_iteration_sees_changes() {
    // Part 288: the direct start of `for … of` over an array must still see every change of `Symbol.iterator` and `next`.
    let src = r#"
        var out = [], a = [1, 2, 3];
        var sum = (x) => { var s = 0; for (var v of x) s += v; return s; };
        out.push(sum(a), [...a].length);
        a[Symbol.iterator] = function* () { yield 10; };
        out.push(sum(a));
        delete a[Symbol.iterator];
        out.push(sum(a));
        (function () { out.push(sum(arguments)); })(4, 5);
        var api = Object.getPrototypeOf([][Symbol.iterator]()), next = api.next;
        api.next = function () { return { done: true }; };
        out.push(sum(a));
        api.next = next;
        var values = Array.prototype[Symbol.iterator];
        Array.prototype[Symbol.iterator] = function () { return values.call([7]); };
        out.push(sum(a));
        Array.prototype[Symbol.iterator] = values;
        var b = [1, 2]; Object.setPrototypeOf(b, { [Symbol.iterator]: values, __proto__: Array.prototype });
        out.push(sum(b), sum(a));
        print(out.join('|'));
    "#;
    assert_eq!(run(src), "6|3|10|6|9|0|7|3|6");
}

#[test]
fn many_regexps_stay_right() {
    // Part 291: the table of translated expressions keeps two places for each; whichever is kept, each gives its own matches.
    let src = r#"
        var ok = 0, n = 3000;
        for (var round = 0; round < 2; round++)
            for (var i = 0; i < n; i++) {
                var r = new RegExp('^a' + i + '(b*)$', i % 2 ? 'i' : '');
                var m = r.exec('a' + i + 'bb'), m2 = r.exec('A' + i + 'b');
                if (m && m[1] === 'bb' && (i % 2 ? m2 && m2[1] === 'b' : m2 === null) && !r.test('a' + (i + 1) + 'x')) ok++;
            }
        print(ok);
    "#;
    assert_eq!(run(src), "6000");
}

#[test]
fn collections_from_lists_see_changed_adders() {
    // Part 292: the engine's own `add` / `set` is done directly; any other one is still called, for each entry.
    let src = r#"
        var out = [];
        var s = new Set([1, 2, 2, 'a', NaN, NaN, -0]);
        out.push(s.size, s.has(0), [...s].join());
        var m = new Map([[1, 'x'], [1, 'y'], ['k', 2]]);
        out.push(m.size, m.get(1), m.get('k'));
        var add = Set.prototype.add, seen = [];
        Set.prototype.add = function (v) { seen.push(v); return add.call(this, v * 10); };
        out.push([...new Set([1, 2])].join(), seen.join());
        Set.prototype.add = add;
        class S extends Set { add(v) { return super.add('s' + v); } }
        out.push([...new S([1, 2])].join());
        var set = Map.prototype.set;
        Map.prototype.set = function (k, v) { return set.call(this, k, v + '!'); };
        out.push(new Map([[1, 'a']]).get(1));
        Map.prototype.set = set;
        try { new Map([1]); } catch (e) { out.push(e.constructor.name); }
        print(out.join('|'));
    "#;
    assert_eq!(run(src), "5|true|1,2,a,NaN,0|2|y|2|10,20|1,2|s1,s2|a!|TypeError");
}

#[test]
fn split_pieces_found_again_stay_right() {
    // Part 301: short pieces of `split` come from a table of recent texts; they must be the same letters, however
    // many different ones go through it.
    let src = r#"
        var out = [];
        var words = [];
        for (var i = 0; i < 20000; i++) words.push('w' + i);
        var back = words.join(',').split(',');
        var same = back.length === words.length && back.every((w, i) => w === words[i]);
        out.push(same, back[19999]);
        for (var r = 0; r < 3; r++) out.push('a b ab ba  a'.split(' ').join('|'));
        out.push('x\u00e9y,\ud83d\ude00,long-piece-of-more-than-nineteen-letters,'.split(',').map((s) => s.length).join());
        var m = {}; 'k1 k2 k3'.split(' ').forEach((k, i) => { m[k] = i; });
        out.push(JSON.stringify(m), 'k2' in m, Object.keys(m).join());
        print(out.join(';'));
    "#;
    assert_eq!(run(src), "true;w19999;a|b|ab|ba||a;a|b|ab|ba||a;a|b|ab|ba||a;3,2,40,0;{\"k1\":0,\"k2\":1,\"k3\":2};true;k1,k2,k3");
}

#[test]
fn object_patterns_and_computed_method_names() {
    // Part 308: a written key of an object pattern is read like `o.name` (getters, prototypes, primitives, order);
    // part 309: the name given to a method with a computed key waits outside the property table.
    let src = r#"
        var out = [];
        var log = [];
        var src = { get a() { log.push('a'); return 1; }, get b() { log.push('b'); return undefined; } };
        var { a, b = (log.push('default'), 2), c = 3 } = src;
        out.push(a, b, c, log.join());
        var { length, charAt } = 'abc';
        out.push(length, typeof charAt);
        function idl(C, { name = C.name, expose = true } = {}) { return name + expose; }
        out.push(idl(class Q {}), idl(class R {}, { name: 'S', expose: false }));
        var t = {}; ({ x: t.p, y: t['q'] } = { x: 5, y: 6 }); out.push(t.p + t.q);
        try { var { z } = null; } catch (e) { out.push(e.constructor.name); }
        var k = 'onx', s = Symbol('q');
        var o = { get [k]() { return 1; }, set [k](v) {}, [s]() {}, ['m' + 1]() {} };
        var d = Object.getOwnPropertyDescriptor(o, k);
        out.push(d.get.name, d.set.name, o[s].name, o.m1.name, JSON.stringify(Object.getOwnPropertyNames(o.m1)));
        out.push(JSON.stringify(Object.getOwnPropertyDescriptor(o.m1, 'name')), o[s].bind(null).name);
        o.m1.extra = 1; out.push(Object.getOwnPropertyNames(o.m1).join(), o.m1.name);
        delete o.m1.name; out.push(o.m1.name === '', Object.getOwnPropertyNames(o.m1).join());
        print(out.join(';'));
    "#;
    assert_eq!(
        run(src),
        "1;2;3;a,b,default;3;function;Qtrue;Sfalse;11;TypeError;get onx;set onx;[q];m1;[\"length\",\"name\"];{\"value\":\"m1\",\"writable\":false,\"enumerable\":false,\"configurable\":true};bound [q];length,name,extra;m1;true;length,extra"
    );
}

#[test]
fn regexp_replace_direct_and_by_the_steps() {
    // Part 313: `replace` with an unchanged RegExp finds the matches directly; lastIndex, RegExp.$1 & co. and the
    // replacer see what the steps of the standard give; any change sends it back to those steps.
    let src = r#"
        var out = [];
        var re = /(a)(x)?/g;
        out.push('banana'.replace(re, function (m, p1, p2, at, s) {
            out.push(re.lastIndex + ':' + RegExp.$1 + ':' + typeof p2 + ':' + at + ':' + s.length);
            return m.toUpperCase();
        }));
        out.push(re.lastIndex, 'aaa'.replace(/a*?/g, '-'), 'aaa'.replace(/^/gm, '>'), 'abc'.replace(/b/, '[$&$`$\'$1]'));
        var st = /a/y; st.lastIndex = 1; out.push('baa'.replace(st, 'X'), st.lastIndex, 'bab'.replace(st, 'X'), st.lastIndex);
        var ne = /b/; ne.lastIndex = 7; out.push('abc'.replace(ne, 'B'), ne.lastIndex);
        out.push('\u{1F600}x'.replace(/(?:)/gu, '.'), 'x-y_z'.replace(/[-_](.)/g, (m, c) => c.toUpperCase()));
        var fr = /a/g; Object.freeze(fr);
        try { 'a'.replace(fr, 'b'); } catch (e) { out.push(e.constructor.name); }
        var ro = /a/g; Object.defineProperty(ro, 'lastIndex', { writable: false });
        try { 'a'.replace(ro, 'b'); } catch (e) { out.push(e.constructor.name); }
        var lo = /a/y; lo.lastIndex = { valueOf() { out.push('valueOf'); return 1; } };
        out.push('ba'.replace(lo, 'c'));
        var calls = 0, ex = /o/g; ex.exec = function (s) { calls++; return RegExp.prototype.exec.call(this, s); };
        out.push('foo'.replace(ex, '0'), calls);
        var ng = /(?<v>o)/g; out.push('foo'.replace(ng, '[$<v>]'), 'foo'.replace(ng, (...a) => typeof a[a.length - 1]));
        var fl = /o/y; Object.defineProperty(fl, 'flags', { value: '' }); fl.lastIndex = 2; out.push('foo'.replace(fl, '0'), fl.lastIndex);
        class Sub extends RegExp {} out.push('aa'.replace(new Sub('a', 'g'), 'b'));
        try { RegExp.$1; } catch (e) { out.push(e.constructor.name); }
        // The same with an own property more (which sends it on the steps of the standard).
        var cases = [['(a)|(b)', 'g', 'abcab', '<$2$1$&>'], ['x*', 'g', 'axxb', '-'], ['(c)', 'y', 'ccd', '$1$1'], ['', 'g', 'ab', '|'],
            ['b(.)', '', 'abcbd', (m, c, i) => c + i], ['(?:)', 'gu', '\u{1F600}', '.'], ['(a)(b)?', 'gi', 'AbA', (...a) => a.join('/')]];
        var seen = (src, fl, str, rep, more) => {
            var r = new RegExp(src, fl); if (more) r.more = 1; r.lastIndex = 1;
            var got = str.replace(r, rep);
            return [got, r.lastIndex, RegExp.$1, RegExp.$2, RegExp.lastMatch, RegExp.leftContext, RegExp.rightContext, RegExp.lastParen].join('/');
        };
        out.push(cases.every((c) => seen(...c, false) === seen(...c, true)) ? 'same' : cases.map((c) => seen(...c, false) + ' vs ' + seen(...c, true)).join(' | '));
        print(out.join(';'));
    "#;
    assert_eq!(
        run(src),
        "0:a:undefined:1:6;0:a:undefined:3:6;0:a:undefined:5:6;bAnAnA;0;-a-a-a-;>aaa;a[bac$1]c;bXa;2;bab;0;aBc;7;.\u{1F600}.x.;xYZ;TypeError;TypeError;valueOf;bc;f00;3;f[o][o];fobjectobject;fo0;3;bb;TypeError;same"
    );
}

#[test]
fn endless_regexp_loops_end_cleanly() {
    // `flags` saying "g" for a RegExp without it: @@replace and @@match never end (the standard's steps); the engine
    // stops with OutOfMemory instead of filling the memory of the computer.
    for src in [
        "var r = /o/; Object.defineProperty(r, 'flags', { value: 'g' }); 'foo'.replace(r, '0');",
        "var r = /o/; Object.defineProperty(r, 'flags', { value: 'g' }); 'foo'.match(r);",
    ] {
        let mut e = Engine::new(Out::default(), Limits { max_memory_bytes: 16 << 20, max_steps: 1_000_000_000, ..Limits::default() });
        assert_eq!(e.eval_script(src, "t.js"), Err(JsError::OutOfMemory), "{src}");
    }
}

#[test]
fn sets_from_arrays_directly_and_by_the_steps() {
    // Part 317: `new Set(array)` takes the elements in one go while nothing can see it; holes, a changed iterator or
    // a changed `add` go on by the steps of the standard.
    let src = r#"
        var out = [];
        var show = (s) => [...s].map(String).join(',') + '/' + s.size;
        out.push(show(new Set([3, 1, 3, -0, 0, NaN, NaN, 'a', 'a'])), Object.is([...new Set([-0])][0], 0));
        Array.prototype[1] = 'p'; out.push(show(new Set([1, , 3]))); delete Array.prototype[1];
        var a = [1, 2]; a.length = 4; out.push(show(new Set(a)));
        out.push(show(new Set([])), show(new Set(new Array(3))));
        var calls = 0, add = Set.prototype.add;
        Set.prototype.add = function (v) { calls++; return add.call(this, v); };
        out.push(show(new Set([5, 6, 5])), calls); Set.prototype.add = add;
        var next = Object.getPrototypeOf([][Symbol.iterator]()).next, seen = 0;
        Object.getPrototypeOf([][Symbol.iterator]()).next = function () { seen++; return next.call(this); };
        out.push(show(new Set([7, 8])), seen); Object.getPrototypeOf([][Symbol.iterator]()).next = next;
        var b = [9, 10]; b[Symbol.iterator] = function* () { yield 11; }; out.push(show(new Set(b)));
        class S extends Set {} out.push(show(new S([1, 1, 2])), new S([1]) instanceof S);
        var big = []; for (var i = 0; i < 5000; i++) big.push(i % 1000); var bs = new Set(big); out.push(bs.size, bs.has(999), bs.has(1000));
        print(out.join(';'));
    "#;
    assert_eq!(run(src), "3,1,0,NaN,a/5;true;1,p,3/3;1,2,undefined/3;/0;undefined/1;5,6/2;3;7,8/2;3;11/1;1,2/2;true;1000;true;false");
}

#[test]
fn new_arrays_keep_their_length_beside() {
    // Part 318: a new array keeps its `length` in itself until something changes its kind; nothing of it shows.
    // Also: `a.length = n` stopped by an element that cannot go keeps the dense elements below it.
    let src = r#"
        var out = [];
        var d = (o, k) => JSON.stringify(Object.getOwnPropertyDescriptor(o, k));
        var a = [1, 2, 3];
        out.push(a.length, d(a, 'length'), a.hasOwnProperty('length'), 'length' in a, Object.getOwnPropertyNames(a).join());
        a.x = 1; a.name = 'n'; out.push(Object.getOwnPropertyNames(a).join(), Reflect.ownKeys(a).length);
        var b = [1, 2, 3, 4]; b.length = 2; out.push(b.length, b.join(), d(b, 'length'));
        b.length = 6; out.push(b.length, JSON.stringify(b), 5 in b);
        var c = [1, 2, 3]; Object.defineProperty(c, 1, { value: 9, configurable: false });
        c.length = 0; out.push(c.length, c.join());
        'use strict';
        var e = [1, 2]; Object.defineProperty(e, 'length', { writable: false }); out.push(d(e, 'length'));
        try { 'use strict'; e.push(3); } catch (x) { out.push(x.constructor.name); } out.push(e.length, e[2]);
        var f = [1, 2]; Object.freeze(f); out.push(Object.isFrozen(f), d(f, 'length')); f[2] = 1; out.push(f.length);
        var g = Object.create([1, 2, 3]); out.push(g.length, g.hasOwnProperty('length')); g.length = 7; out.push(g.length, g.hasOwnProperty('length'), Object.getPrototypeOf(g).length);
        var h = []; h[5] = 1; out.push(h.length); h.pop(); out.push(h.length, JSON.stringify(h));
        var i = [1, 2, , ]; out.push(i.length, i.pop(), i.length);
        var j = new Array(4); out.push(j.length, d(j, 'length'), Object.keys(j).length);
        class A extends Array {} var k = new A(3); out.push(k.length, k instanceof A, A.from([1, 2]).length, k.map(x => x).length);
        var l = [1, 2, 3]; out.push(Object.defineProperty(l, 'length', { value: 1 }).join(), d(l, 'length'));
        try { Object.defineProperty(l, 'length', { value: 2, enumerable: true }); } catch (x) { out.push(x.constructor.name); }
        try { Object.defineProperty(l, 'length', { get() {} }); } catch (x) { out.push(x.constructor.name); }
        try { l.length = -1; } catch (x) { out.push(x.constructor.name); }
        var m = [1, 2]; Object.preventExtensions(m); m.length = 5; out.push(m.length); m.length = 1; out.push(m.join(), Object.isExtensible(m));
        var n = [1, 2, 3]; Object.seal(n); out.push(d(n, 'length'), Object.isSealed(n));
        var o = [3, 1, 2]; o.sort(); o.reverse(); o.splice(1, 1, 7, 8); o.unshift(0); o.shift(); out.push(o.join(), o.length);
        var p = [1, 2, 3]; delete p.length; out.push(delete p.length, p.length);
        var q = [1, 2]; var pr = new Proxy(q, {}); out.push(pr.length, Object.getOwnPropertyNames(pr).join()); pr.length = 1; out.push(q.length);
        var r = [1, 2, 3]; out.push(Array.prototype.concat.call(r, [4]).length, [...r, ...r].length, Array.from({ length: 3 }).length, r.slice(1).length);
        var s = 'a,b,c'.split(','); out.push(s.length, d(s, 'length'));
        var t = [1, 2, 3]; t.length = 3.0; t.length = '2'; out.push(t.length);
        var u = [1]; u[4294967294] = 2; out.push(u.length); try { u.push(1, 2); } catch (x) { out.push(x.constructor.name, u.length); }
        var w = /(a)/.exec('xa'); out.push(w.length, Object.getOwnPropertyNames(w).join());
        var fn = Object.create(function ff() {}); fn.name = 'x'; out.push(fn.name, fn.hasOwnProperty('name'));
        var v = [1, 2]; Object.defineProperty(v, 'length', { value: 2, writable: true, enumerable: false, configurable: false }); out.push(d(v, 'length'));
        var z = [1,2,3]; for (var key in z) out.push('k' + key); out.push(JSON.stringify(Object.entries(z)));
        print(out.join(';'));
    "#;
    assert_eq!(run(src), "3;{\"value\":3,\"writable\":true,\"enumerable\":false,\"configurable\":false};true;true;0,1,2,length;0,1,2,length,x,name;6;2;1,2;{\"value\":2,\"writable\":true,\"enumerable\":false,\"configurable\":false};6;[1,2,null,null,null,null];false;2;1,9;{\"value\":2,\"writable\":false,\"enumerable\":false,\"configurable\":false};TypeError;2;;true;{\"value\":2,\"writable\":false,\"enumerable\":false,\"configurable\":false};2;3;false;7;true;3;6;5;[null,null,null,null,null];3;;2;4;{\"value\":4,\"writable\":true,\"enumerable\":false,\"configurable\":false};0;3;true;2;3;1;{\"value\":1,\"writable\":true,\"enumerable\":false,\"configurable\":false};TypeError;TypeError;RangeError;5;1;false;{\"value\":3,\"writable\":true,\"enumerable\":false,\"configurable\":false};true;3,7,8,1;4;false;3;2;0,1,length;1;4;6;3;2;3;{\"value\":3,\"writable\":true,\"enumerable\":false,\"configurable\":false};2;4294967295;RangeError;4294967295;2;0,1,length,index,input,groups;ff;false;{\"value\":2,\"writable\":true,\"enumerable\":false,\"configurable\":false};k0;k1;k2;[[\"0\",1],[\"1\",2],[\"2\",3]]");
}

#[test]
fn species_of_plain_arrays_without_calls() {
    // Part 319: a plain array of this realm gets its result array directly; anything changed goes by the standard.
    let src = r#"
        var out = [];
        var a = [1, 2, 3];
        out.push(a.map(x => x * 2).join(), a.filter(x => x > 1).length, a.slice(1).constructor === Array, Object.getPrototypeOf(a.map(x => x)) === Array.prototype);
        class B extends Array {} var b = B.from([1, 2]); out.push(b.map(x => x) instanceof B, b.slice() instanceof B);
        var c = [1, 2]; c.constructor = function () { return { length: 0 }; }; c.constructor[Symbol.species] = undefined; out.push(Array.isArray(c.map(x => x)));
        var d = [1]; d.constructor = { [Symbol.species]: function (n) { this.n = n; } }; out.push(d.map(x => x).n);
        var g = Object.getOwnPropertyDescriptor(Array, Symbol.species);
        Object.defineProperty(Array, Symbol.species, { get() { return function (n) { this.made = n; }; }, configurable: true });
        out.push([1, 2].map(x => x).made, [1, 2, 3].filter(x => x).made); Object.defineProperty(Array, Symbol.species, g);
        var M = Object.getOwnPropertyDescriptor(Map, Symbol.species).get; Object.defineProperty(Array, Symbol.species, { get: M, configurable: true });
        out.push(Array.isArray([1].map(x => x))); Object.defineProperty(Array, Symbol.species, g);
        var ctor = Array.prototype.constructor; Array.prototype.constructor = Object; out.push(Array.isArray([1].map(x => x))); Array.prototype.constructor = ctor;
        Object.defineProperty(Array.prototype, 'constructor', { get() { out.push('got'); return Array; }, configurable: true }); [1].map(x => x); Object.defineProperty(Array.prototype, 'constructor', { value: ctor, writable: true, configurable: true });
        var e = [1, 2, 3]; Object.setPrototypeOf(e, Object.create(Array.prototype)); out.push(e.map(x => x).length);
        var big = new Array(10000).fill(1).map((x, i) => i); out.push(big.length, big[9999], big.slice(5000).length, [1,[2,[3]]].flat(2).join(), [1,2].flatMap(x=>[x,x]).join(), [1,2,3].splice(1).join(), [].concat([1],[2]).join());
        print(out.join(';'));
    "#;
    assert_eq!(run(src), "2,4,6;2;true;true;true;true;true;1;2;0;true;true;got;3;10000;9999;5000;1,2,3;1,1,2,2;2,3;1,2");
}

/// A text of mostly ASCII with other letters between (part 325): every letter read in its place.
#[test]
fn source_text_with_ascii_runs_and_other_letters() {
    assert_eq!(run("var ă = 'ș€😀x'; /* ţ */ var abcdefghijklmnop = 'qrstuvwxyz0123456789'; print(ă.length, ă.codePointAt(2), abcdefghijklmnop.length, 'é'.length)"), "5 128512 20 1");
    assert_eq!(run("print('abcdefg')"), "abcdefg");
    assert_eq!(run("print(1)//ß"), "1");
}

/// Classes with many members and object literals with accessors (parts 339–340): the tables made at once and the
/// methods put directly give the same properties, attributes and order as the whole way.
#[test]
fn class_and_literal_members_put_directly() {
    let src = r#"
        var d = (o, k) => { var x = Object.getOwnPropertyDescriptor(o, k); return [typeof x.value, typeof x.get, typeof x.set, x.writable, x.enumerable, x.configurable].join(); };
        class A { a() {} b() {} c() {} get g() { return 1; } set g(v) {} d() {} e() {} f() {} h() {} i() {} j() {} k() {} static s() {} static get t() { return 2; } static u = 3; 'q'() {} 7() {} a() { return 'again'; } get b() { return 'now a getter'; } }
        var out = [Object.getOwnPropertyNames(A.prototype).join(), Object.getOwnPropertyNames(A).join()];
        out.push(d(A.prototype, 'a'), d(A.prototype, 'g'), d(A.prototype, 'b'), new A().a(), new A().b, A.t, A.u);
        var o = { x: 1, get x() { return 2; }, set y(v) { this.z = v; }, get y() { return 'y'; }, m() {}, set x(v) {} };
        out.push(Object.keys(o).join(), d(o, 'x'), d(o, 'y'), d(o, 'm'), o.y, (o.y = 5, o.z));
        var p = { get w() { return 1; }, w: 9 }; out.push(d(p, 'w'), p.w);
        print(out.join(';'));
    "#;
    assert_eq!(
        run(src),
        "7,constructor,a,b,c,g,d,e,f,h,i,j,k,q;length,name,prototype,s,t,u;function,undefined,undefined,true,false,true;undefined,function,function,,false,true;undefined,function,undefined,,false,true;again;now a getter;2;3;x,y,m;undefined,function,function,,true,true;undefined,function,function,,true,true;function,undefined,undefined,true,true,true;y;5;number,undefined,undefined,true,true,true;9"
    );
}

/// Array literals put their elements as own data properties, whatever the prototypes say (part 342), with holes and
/// spreads between.
#[test]
fn array_literal_elements_ignore_prototype_setters() {
    let src = r#"
        Object.defineProperty(Array.prototype, '1', { set(v) { throw new Error('setter ' + v); }, configurable: true });
        var a = [1, 2, , 4, ...'xy', ...[5, , 6]], b = [...a.slice(0, 2), 9];
        var own = (x, i) => Object.prototype.hasOwnProperty.call(x, i);
        print(a.length, own(a, 1), own(a, 2), a[1], a[4], own(a, 8), a.join(), b.join());
        delete Array.prototype[1];
        var f = Object.freeze([1]); print(f.length, [...f, 2].length);
    "#;
    assert_eq!(run(src), "9 true false 2 x true 1,2,,4,x,y,5,,6 1,2,9\n1 2");
}

/// Part 348: the steps of an engine iterator whose `next` is of another realm are done directly, in that realm:
/// the same values, the `[k, v]` of `entries()` made there, and the iterator moved on as by the calls.
#[test]
fn iterators_of_another_realm_step_directly() {
    let src = r#"
        var other = $262.createRealm().global;
        var a = other.eval('[1, 2, 3]'), m = other.eval('new Map([[1, "a"], [2, "b"]])'), s = other.eval('new Set([4, 5])');
        var out = [];
        for (var x of a) out.push(x);
        var [p, ...q] = a.entries();
        out.push(p.join(':'), p instanceof Array, p instanceof other.Array, q.length);
        for (var [k, v] of m) out.push(k + v);
        out.push([...s].join('+'), [...other.eval('"xy"')].join('|'));
        var it = a.values(); var [first] = it; out.push(first, it.next().value);
        print(out.join(' '));
    "#;
    let mut e = Engine::new(Out::default(), Limits::default());
    e.enable_test262_host();
    assert_eq!(e.eval_script(src, "t.js").err(), None);
    assert_eq!(e.host().0.trim_end(), "1 2 3 0:1 false true 2 1a 2b 4+5 x|y 1 2");
}

/// Part 349: a function of the engine from another realm, called on the short way, runs in its realm: what it makes
/// (errors, arrays) is of that realm, and the caller's realm is back after it, also when it throws.
#[test]
fn engine_functions_of_another_realm_run_there() {
    let src = r#"
        var other = $262.createRealm().global;
        var of = other.Array.of, keys = other.Object.keys, push = other.Array.prototype.push;
        var e; try { push.call(Object.freeze([])); } catch (x) { e = x; }
        var a = of(1, 2), k = keys({ p: 1 });
        print(a instanceof other.Array, a instanceof Array, k instanceof other.Array, e instanceof other.TypeError,
            e instanceof TypeError, [] instanceof Array, Object.getPrototypeOf([]) === Array.prototype);
    "#;
    let mut e = Engine::new(Out::default(), Limits::default());
    e.enable_test262_host();
    assert_eq!(e.eval_script(src, "t.js").err(), None);
    assert_eq!(e.host().0.trim_end(), "true false true true false true true");
}

/// Part 354: a RegExp made by the engine (a literal, `match`, `search`) has its own `lastIndex` 0 from the start,
/// writable, neither enumerable nor configurable, the only own property; `new RegExp` and subclasses are as before.
#[test]
fn regexp_create_has_last_index_zero() {
    let out = run(r#"
        var seen = [];
        for (var i = 0; i < 2; i++) { var r = /a(b)?/g; seen.push(r.lastIndex, r.exec('ab')[0], r.lastIndex); }
        var d = Object.getOwnPropertyDescriptor(/x/, 'lastIndex');
        seen.push(d.value, d.writable, d.enumerable, d.configurable, Object.getOwnPropertyNames(/x/y).join());
        var m; 'xay'.search({ toString() { m = 1; return 'a'; } });
        class R extends RegExp {} var s = new R('q', 'g');
        seen.push(m, s.lastIndex, s instanceof R, 'abc'.match('b').index, Object.isExtensible(/z/));
        print(seen.join(' '));
    "#);
    assert_eq!(out.trim_end(), "0 ab 2 0 ab 2 0 true false false lastIndex 1 0 true 1 true");
}

/// Part 356: the backtrack list kept between runs of the expression machine; lookarounds (runs inside a run) and a
/// run that stops with an error leave nothing behind for the next one.
#[test]
fn regexp_backtrack_list_kept_between_runs() {
    let out = run(r#"
        var r = /(a|ab)(?=(c|bc)(?!x))\w*?d/g, s = 'xxabcd abcxd abbcd abcd', seen = [];
        for (var m; (m = r.exec(s)) !== null;) seen.push(m.index + ':' + m[0] + ':' + m[1] + ':' + m[2]);
        var deep = /(?<=(a+)+b)c/.exec('aaabc');
        seen.push(deep.index, deep[1], 'aaa'.replace(/a*?(?=a)/g, '-'), /^(?:(a)|b)*$/.exec('abab')[1]);
        print(seen.join(' '));
    "#);
    assert_eq!(out.trim_end(), "2:abcd:a:bc 13:abbcd:ab:bc 19:abcd:a:bc 4 aaa -a-a-a");
}

/// Part 362: a text cut again the same way by `split` gives its kept pieces, in a new array each time; a limit,
/// another separator or many long texts (the kept memory let go and filled again) give the same as cutting.
#[test]
fn split_keeps_pieces_of_a_cut() {
    let out = run(r#"
        var t = 'a,bb,,ccc', seen = [];
        var x = t.split(','), y = ('a,b' + 'b,,ccc').split(','), z = t.split(',', 2);
        x.push('q'); x[0] = 'w';
        seen.push(x !== y, y.join('|'), y.length, z.join('|'), t.split(',,').join('|'), t.split(',').join('|'));
        var ok = true;
        for (var k = 0; k < 3; k++)
            for (var i = 0; i < 150; i++) {
                var s = ('x' + i + ' ').repeat(2000), p = s.split(' ');
                if (p.length !== 2001 || p[1999] !== 'x' + i || p[2000] !== '') ok = false;
            }
        seen.push(ok, ''.split(',').length, 'abc'.split('').join('|'), 'abc'.split('abcd').join('|'));
        print(seen.join(' '));
    "#);
    assert_eq!(out.trim_end(), "true a|bb||ccc 4 a|bb a,bb|ccc a|bb||ccc true 1 a|b|c abc");
}

/// A name declared twice is found among thousands of names by the index, and the list is looked through only then
/// (part 365): the errors are the same, with few names or many, for functions at the top and lexical names.
#[test]
fn declared_twice_among_many_names() {
    let out = run(r#"
        const many = (k) => Array.from({ length: k }, (_, i) => 'const n' + i + ' = ' + i + ';').join('');
        const tries = [
            'function f() {} let f;', 'let f; function f() {}', 'function f() {} var f; function f() {}',
            'var f; let f;', 'let f; var f;', 'function g(a) { function a() {} var a; return typeof a } g(1)',
            '{ function h() {} let h; }', 'try {} catch (e) { let e; }', 'try {} catch (e) { var e; }',
        ];
        const seen = [];
        for (const k of [0, 3000]) for (const t of tries) {
            let r;
            try { (0, eval)('(function () {' + many(k) + t + '})'); r = 'ok'; } catch (e) { r = e.name; }
            seen.push(r);
        }
        print(seen.slice(0, 9).join(' '));
        print(seen.slice(0, 9).join() === seen.slice(9).join());
    "#);
    assert_eq!(out, "SyntaxError SyntaxError ok SyntaxError SyntaxError ok SyntaxError SyntaxError ok\ntrue");
}

/// A block with its own names that takes an environment given back before (part 368): its places start empty each
/// time (in the dead zone until declared), whatever the block before it held, bigger or smaller.
#[test]
fn block_environments_used_again_start_fresh() {
    let out = run(r#"
        const seen = [];
        for (let i = 0; i < 3; i++) {
            { let a, b, c, d; seen.push([a, b, c, d].every((x) => x === undefined)); a = b = c = d = i; }
            { let x; seen.push(x === undefined); x = 'kept?'; const f = () => x; seen.push(f()); }
            { try { y; seen.push('no'); } catch (e) { seen.push(e.name); } let y = i; seen.push(y); }
        }
        print(seen.join(' '));
    "#);
    assert_eq!(out.trim_end(), "true true kept? ReferenceError 0 true true kept? ReferenceError 1 true true kept? ReferenceError 2");
}

#[test]
fn function_environments_used_again_start_fresh() {
    // Part 369: a function's environment taken back and given to a call with more (or fewer) slots starts empty;
    // objects made in slots the collector freed are whole.
    let out = run(r#"
        const seen = [];
        function small(v) { var a; seen.push(a === undefined); a = v; return a; }
        function big(v) { var a, b, c, d, e, f, g, h; seen.push([a, b, c, d, e, f, g, h].every((x) => x === undefined)); a = b = c = d = e = f = g = h = v; return h; }
        for (let i = 0; i < 3; i++) { small(i); big(i); small(i); }
        let objs = [];
        for (let i = 0; i < 20000; i++) { objs.push({ i, s: 'x' + i }); if (objs.length > 50) objs = []; }
        const o = { p: 1 };
        seen.push(Object.keys(o).join(), objs.every((x, k) => typeof x.i === 'number' && x.s === 'x' + x.i));
        print(seen.join(' '));
    "#);
    assert_eq!(out.trim_end(), "true true true true true true true true true p true");
}
