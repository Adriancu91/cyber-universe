// Dates and hours written with the keys (part 105), in the same way as `gesturi.js`: LISTA=date.js node ruleaza.mjs
const G = globalThis.GESTURI = {};
const K = (...c) => c.map((x) => ['key', x]), D = (t) => [...t].map((x) => ['key', `Digit${x}`]);
const B = 'style="display:block;width:260px;height:40px;margin:0 0 10px 0;box-sizing:border-box"';
const g = (name, html, steps, script) => { G[name] = { html, steps: [['focus', '#a'], ...steps], script }; };
g('zi-scrisa', `<input id=a type=date ${B}><input id=b ${B}>`, [...D('14122026'), ...K('Tab')]);
g('zi-cifre-scurte', `<input id=a type=date ${B}><input id=b ${B}>`, [...D('552026')]);
g('zi-pe-jumatate', `<input id=a type=date ${B}><input id=b ${B}>`, [...D('14'), ...K('Tab', 'Tab')]);
g('zi-sageti-gol', `<input id=a type=date ${B}><input id=b ${B}>`, K('ArrowUp', 'ArrowRight', 'ArrowDown', 'ArrowRight', 'ArrowUp', 'ArrowUp', 'ArrowLeft', 'ArrowUp'));
g('zi-stearsa', `<input id=a type=date value=2026-12-14 ${B}><input id=b ${B}>`, [...K('Backspace'), ...D('15'), ...K('ArrowLeft', 'Delete'), ...D('03')]);
g('zi-care-nu-exista', `<input id=a type=date value=2026-01-31 ${B}><input id=b ${B}>`, K('ArrowRight', 'ArrowUp', 'ArrowUp'));
g('ora-scrisa', `<input id=a type=time ${B}><input id=b ${B}>`, [...D('0930'), ...K('ArrowUp', 'ArrowLeft', 'ArrowDown')]);
g('ora-se-intoarce', `<input id=a type=time value=23:59 ${B}><input id=b ${B}>`, K('ArrowUp', 'ArrowRight', 'ArrowUp', 'ArrowDown'));
g('zi-si-ora', `<input id=a type=datetime-local ${B}><input id=b ${B}>`, [...D('14122026'), ...K('ArrowRight'), ...D('0815')]);
g('luna', `<input id=a type=month value=2026-12 ${B}><input id=b ${B}>`, K('ArrowUp', 'ArrowRight', 'ArrowDown', 'Backspace'));
g('zi-doar-citita', `<input id=a type=date readonly value=2026-12-14 ${B}><input id=b ${B}>`, K('ArrowUp', 'Backspace', 'Tab', 'Tab', 'Tab'));
g('zi-inapoi', `<input id=c ${B}><input id=a type=date value=2026-12-14 ${B}>`, [...K('Tab', 'Tab'), ['chord', 'ShiftLeft', 'Tab'], ['chord', 'ShiftLeft', 'Tab'], ['chord', 'ShiftLeft', 'Tab']]);
