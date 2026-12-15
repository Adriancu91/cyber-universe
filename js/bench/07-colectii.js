// Map, Set and objects used as dictionaries.
(function () {
  const m = new Map(), o = {}, st = new Set();
  for (let i = 0; i < 60000; i++) { const k = 'key' + (i * 17) % 5000; m.set(k, (m.get(k) || 0) + 1); o[k] = (o[k] || 0) + 1; st.add(i % 3000); }
  if (m.size !== 5000 || Object.keys(o).length !== 5000 || st.size !== 3000) throw new Error('sizes');
  let a = 0, b = 0;
  for (const [k, v] of m) a += v;
  for (const k in o) b += o[k];
  if (a !== 60000 || b !== 60000) throw new Error('sums');
  const ids = new Map();
  for (let i = 0; i < 40000; i++) ids.set(i, i + 1);
  let t = 0;
  for (let i = 0; i < 40000; i += 1) { if (ids.has(i)) t += ids.get(i); if (i % 4 === 0) ids.delete(i); }
  if (ids.size !== 30000 || t !== 800020000) throw new Error('ids');
})();
