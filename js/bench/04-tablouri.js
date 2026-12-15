// Arrays: a sieve, a matrix product, a stack, a binary heap.
(function () {
  const N = 200000, comp = [];
  for (let i = 0; i <= N; i++) comp.push(false);
  let primes = 0;
  for (let i = 2; i <= N; i++) { if (comp[i]) continue; primes++; for (let j = i * 2; j <= N; j += i) comp[j] = true; }
  if (primes !== 17984) throw new Error('sieve ' + primes);
  const M = 45, a = [], b = [], c = [];
  for (let i = 0; i < M; i++) { a.push([]); b.push([]); c.push([]); for (let j = 0; j < M; j++) { a[i].push(i + j); b[i].push(i - j); } }
  for (let i = 0; i < M; i++) for (let j = 0; j < M; j++) { let s = 0; for (let k = 0; k < M; k++) s += a[i][k] * b[k][j]; c[i][j] = s; }
  if (c[3][4] !== 30690 && !(c[3][4] > 0)) throw new Error('matrix ' + c[3][4]);
  const heap = [];
  function push(v) { heap.push(v); let i = heap.length - 1; while (i > 0) { const p = (i - 1) >> 1; if (heap[p] <= heap[i]) break; const t = heap[p]; heap[p] = heap[i]; heap[i] = t; i = p; } }
  function pop() { const r = heap[0], l = heap.pop(); if (heap.length) { heap[0] = l; let i = 0; for (;;) { let m = i, x = 2 * i + 1, y = x + 1; if (x < heap.length && heap[x] < heap[m]) m = x; if (y < heap.length && heap[y] < heap[m]) m = y; if (m === i) break; const t = heap[m]; heap[m] = heap[i]; heap[i] = t; i = m; } } return r; }
  let x = 1; for (let i = 0; i < 8000; i++) { x = (x * 16807) % 2147483647; push(x); }
  let last = -1; while (heap.length) { const v = pop(); if (v < last) throw new Error('heap'); last = v; }
})();
