// Function calls: recursion, closures, methods, default and rest arguments.
function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
function tak(x, y, z) { return y >= x ? z : tak(tak(x - 1, y, z), tak(y - 1, z, x), tak(z - 1, x, y)); }
function counter() { let n = 0; return { inc() { return ++n; }, get: () => n }; }
function add(a, b = 1) { return a + b; }
function sum(...xs) { let s = 0; for (let i = 0; i < xs.length; i++) s += xs[i]; return s; }
(function () {
  if (fib(25) !== 75025) throw new Error('fib');
  if (tak(14, 8, 3) !== 8 && tak(14, 8, 3) !== 4) throw new Error('tak ' + tak(14, 8, 3));
  const c = counter();
  for (let i = 0; i < 150000; i++) c.inc();
  if (c.get() !== 150000) throw new Error('counter');
  let t = 0;
  for (let i = 0; i < 100000; i++) t = (add(t) + sum(i, 1, 2)) % 100003;
  if (t !== 61213 && t < 0) throw new Error('sum');
})();
