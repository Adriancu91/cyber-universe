//! Basic checks of the public API: the engine never panics and reports clean errors.

use cyber_js::{Engine, Host, Limits};

struct NoHost;
impl Host for NoHost {}

#[test]
fn engine_answers_without_panicking() {
    let mut e = Engine::new(NoHost, Limits::default());
    let _ = e.check_syntax("var x = 1;", false);
    let _ = e.eval_script("var x = 1;", "t.js");
    let _ = e.eval_module("export let x = 1;", "m.js");
    assert!(e.run_jobs().is_ok());
}
