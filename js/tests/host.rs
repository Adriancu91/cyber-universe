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
