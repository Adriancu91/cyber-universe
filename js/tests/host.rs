//! Host objects: the way the DOM will enter at N3b.

use cyber_js::{Engine, Host, HostValue, Limits};

#[derive(Default)]
struct Dom {
    title: String,
    out: String,
    listener: Option<u32>,
}

impl Host for Dom {
    fn print(&mut self, t: &str) {
        self.out.push_str(t);
        self.out.push('\n');
    }
    fn host_get(&mut self, obj: u64, key: &str) -> Option<HostValue> {
        match (obj, key) {
            (1, "title") => Some(HostValue::String(self.title.clone())),
            (1, "getElementById") => Some(HostValue::Function(10)),
            (1, "onclick") => Some(HostValue::Function(11)),
            (2, "id") => Some(HostValue::String("main".into())),
            _ => None,
        }
    }
    fn host_set(&mut self, obj: u64, key: &str, value: HostValue) -> bool {
        if (obj, key) == (1, "title") {
            if let HostValue::String(s) = value {
                self.title = s;
            }
            return true;
        }
        false
    }
    fn host_call(&mut self, func: u64, this: Option<u64>, args: &[HostValue]) -> Result<HostValue, String> {
        match (func, this) {
            (10, Some(1)) => Ok(if args.first() == Some(&HostValue::String("main".into())) { HostValue::Object(2) } else { HostValue::Null }),
            (11, Some(1)) => {
                if let Some(HostValue::JsObject(f)) = args.first() {
                    self.listener = Some(*f);
                }
                Ok(HostValue::Undefined)
            }
            _ => Err("bad call".into()),
        }
    }
}

#[test]
fn host_objects_and_functions() {
    let mut e = Engine::new(Dom { title: "start".into(), ..Dom::default() }, Limits::default());
    e.define_host_global("document", 1);
    let r = e.eval_script(
        "print(document.title); document.title = 'new'; var el = document.getElementById('main'); \
         print(el.id, el === document.getElementById('main'), document.getElementById('x')); \
         document.onclick(function (n) { print('clicked ' + n); return n * 2; });",
        "t.js",
    );
    assert_eq!(r, Ok(()));
    assert_eq!(e.host().title, "new");
    let f = e.host().listener.expect("listener registered");
    e.keep_alive(f);
    assert_eq!(e.call_js(f, &[HostValue::Number(21.0)]), Ok(HostValue::Number(42.0)));
    assert_eq!(e.host().out, "start\nmain true null\nclicked 21\n");
    match e.eval_script("document.getElementById.call(5)", "t.js") {
        Err(cyber_js::JsError::Thrown { name, .. }) => assert_eq!(name, "TypeError"),
        other => panic!("{other:?}"),
    }
}

/// The collector works also while a long script runs inside `apply` / `call`, and loses nothing that they were given.
#[test]
fn long_scripts_inside_apply_do_not_fill_the_memory() {
    let mut e = Engine::new(Dom::default(), Limits { max_memory_bytes: 64 << 20, max_steps: 200_000_000, ..Limits::default() });
    let r = e.eval_script(
        "function f(o) { var s = 0; for (var i = 0; i < 300000; i++) { var x = { a: [i] }; s += x.a[0]; } return s + o.k[0]; } \
         print(f.apply({ t: [1] }, [{ k: [5] }]), f.call(null, { k: [6] }), Reflect.apply(f, null, { length: 1, get 0() { return { k: [7] }; } })); \
         Promise.resolve().then(function () { print(f.apply(null, [{ k: [8] }])); });",
        "t.js",
    );
    assert_eq!(r, Ok(()));
    assert_eq!(e.run_jobs(), Ok(()));
    assert_eq!(e.host().out, "44999850005 44999850006 44999850007\n44999850008\n");
}

/// The collector may come at the very moment a realm is being made: what the realm is made from has to stay.
#[test]
fn realms_made_while_memory_is_collected() {
    for before in (760..820).map(|k| k * 250) {
        let mut e = Engine::new(Dom::default(), Limits { max_steps: 2_000_000_000, ..Limits::default() });
        let p = e.compile_prelude("(function (make, part) { if (part) { for (let i = 0; i < 20; i++) ({ i }); return part.url; } globalThis.part = () => make({ url: 'x' }); })").expect("the prelude compiles");
        e.set_prelude(&p);
        e.run_prelude(&[]).expect("the prelude runs");
        let script = format!("for (let i = 0; i < {before}; i++) ({{ i }}); if (part() !== 'x') throw new Error('gone')");
        assert_eq!(e.eval_script(&script, "t.js").err(), None, "{before}");
    }
}

/// The names of the prelude's code and the engine's own keys are the same copies (part 324): property work is the
/// same in the engine that compiled the prelude, in another one that reuses it, and in the realms both make.
#[test]
fn prelude_names_shared_with_the_engine() {
    let prelude = "(function (make, part) { \
        class A { get next() { return 1; } prototype() { return 2; } enumerable() { return 3; } } \
        const o = {}; Object.defineProperty(o, 'k', { enumerable: false, configurable: true, writable: false, value: 4 }); \
        const d = Object.getOwnPropertyDescriptor(o, 'k'); const it = [5, 6][Symbol.iterator](); it.next(); \
        const r = [new A().next, new A().prototype(), new A().enumerable(), d.enumerable, d.configurable, d.value, it.next().value, \
          typeof A.prototype.constructor, Object.keys({ mix: 1, name: 2, length: 3 }).join()].join(' '); \
        if (part) return r; globalThis.inner = () => make(1); globalThis.outerResult = r; })";
    let mut first = Engine::new(Dom::default(), Limits::default());
    let p = first.compile_prelude(prelude).expect("the prelude compiles");
    let mut second = Engine::new(Dom::default(), Limits::default());
    for e in [&mut first, &mut second] {
        e.set_prelude(&p);
        e.run_prelude(&[]).expect("the prelude runs");
        let r = e.eval_script("print(outerResult); print(inner()); const q = { enumerable: true, value: 7 }; \
            print(Object.getOwnPropertyDescriptor(Object.defineProperty({}, 'x', q), 'x').enumerable, Function.prototype.name === '', [1, 2].map(x => x * 2).length)", "t.js");
        assert_eq!(r, Ok(()));
    }
    let want = "1 2 3 false true 4 6 function mix,name,length\n1 2 3 false true 4 6 function mix,name,length\ntrue true 2\n";
    assert_eq!(first.host().out, want);
    assert_eq!(second.host().out, want);
}

/// The bodies of arrow functions in the prelude are only skipped, and read at their first call (part 363): they see
/// `super`, `new.target`, `this` and the names around them as when read at once; those with `arguments` or `eval`
/// are read at once. The spaces and comments skipped quickly (part 363) end where the slow way ends.
#[test]
fn prelude_arrows_read_at_first_call() {
    let prelude = r#"(function (make, part) { 'use strict';
        class B { m() { return 'b'; } }
        class C extends B { m() { const f = () => { /* é */ return super.m() + 'c'; }; return f(); }
          constructor() { super(); const g = () => { return new.target === C; }; this.t = g(); } }
        function N() { const h = () => { // ü
            return new.target === N; }; return h(); }
        function A() { const k = () => { return arguments.length; }; return k(); }
        function E() { const x = 3; const k = () => { return eval('x + 1'); }; return k(); }
        const o = { v: 5, get w() { const a = () => { return this.v; }; return a(); } };
        let n = 0; const inc = () => { n++; const deep = (y) => { return `${y}${/}/.source}`; }; return deep(n); };
        const as = async () => { await null; return 'async'; };
        const lines = () => {
          const z = 1
          --> not code
          return z;
        };
        const r = [new C().m(), new C().t, new N(), N(), A(1, 2, 3), E(), o.w, inc(), inc(), n, lines()].join(' ');
        globalThis.later = as;
        if (part) return r; globalThis.outerResult = r; })"#;
    let (whole, skipped) = cyber_js::parser::check_lazy_reading(prelude, Limits::default().max_nesting).expect("the same tree");
    assert!(skipped < whole, "{skipped} {whole}");
    let mut e = Engine::new(Dom::default(), Limits::default());
    let p = e.compile_prelude(prelude).expect("the prelude compiles");
    e.set_prelude(&p);
    e.run_prelude(&[]).expect("the prelude runs");
    assert_eq!(e.eval_script("print(outerResult); later().then(print)", "t.js"), Ok(()));
    assert_eq!(e.run_jobs(), Ok(()));
    assert_eq!(e.host().out, "bc true [object Object] false 3 4 5 1} 2} 2 1\nasync\n");
}

/// `put` of the prelude (part 370) defines what `Object.defineProperty` with the same descriptor would, an `undefined`
/// flag being a missing field.
#[test]
fn prelude_put_is_define_property() {
    let prelude = r#"(function (make) { 'use strict';
        const out = [], show = (o, k) => JSON.stringify(Object.getOwnPropertyDescriptor(o, k));
        const a = {}, b = {};
        make.put(a, 'x', 1, true, undefined, true); Object.defineProperty(b, 'x', { value: 1, writable: true, configurable: true });
        out.push(show(a, 'x'), show(a, 'x') === show(b, 'x'));
        for (const o of [a, b]) Object.defineProperty(o, 'y', { get() { return 0; }, enumerable: true, configurable: true });
        make.put(a, 'y', 2, true, undefined, true); Object.defineProperty(b, 'y', { value: 2, writable: true, configurable: true });
        out.push(show(a, 'y'), show(a, 'y') === show(b, 'y'));
        const s = Symbol('t');
        make.put(a, s, 'n', undefined, undefined, 1);
        out.push(show(a, s));
        make.put(a, 7, 'seven', 0, 'yes', undefined);
        out.push(show(a, '7'), Reflect.ownKeys(a).map(String).join());
        Object.freeze(b);
        try { make.put(b, 'z', 1); out.push('no'); } catch (e) { out.push(e instanceof TypeError); }
        try { make.put(a, 'x', 3, true, false, false); make.put(a, 'x', 4, undefined, true); out.push('no'); } catch (e) { out.push(e instanceof TypeError, a.x); }
        try { make.put(1, 'z', 1); out.push('no'); } catch (e) { out.push(e instanceof TypeError); }
        globalThis.r = out.join('|'); })"#;
    let mut e = Engine::new(Dom::default(), Limits::default());
    let p = e.compile_prelude(prelude).expect("the prelude compiles");
    e.set_prelude(&p);
    e.run_prelude(&[]).expect("the prelude runs");
    assert_eq!(e.eval_script("print(r)", "t.js"), Ok(()));
    assert_eq!(
        e.host().out,
        "{\"value\":1,\"writable\":true,\"enumerable\":false,\"configurable\":true}|true|\
         {\"value\":2,\"writable\":true,\"enumerable\":true,\"configurable\":true}|true|\
         {\"value\":\"n\",\"writable\":false,\"enumerable\":false,\"configurable\":true}|\
         {\"value\":\"seven\",\"writable\":false,\"enumerable\":true,\"configurable\":false}|7,x,y,Symbol(t)|true|true|3|true\n"
    );
}
