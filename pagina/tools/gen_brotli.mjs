// Writes src/brotli_dictionar.bin (the dictionary of RFC 7932, Appendix A: 122 784 bytes) and prints the list of word
// transforms (Appendix B) for src/brotli.rs.
//
// Both are data of the RFC. The text of the RFC cannot be downloaded where this runs, so the data is asked from a
// decoder (the one inside Node.js, used only as a black box): for every word we write a tiny compressed stream, after
// the RFC, that contains nothing but a reference to that word. The size is the one that follows from the RFC (122 784);
// the CRC-32 below is only the one of the first run, so that a later run gives the same (not compared with the RFC).
//
//   node tools/gen_brotli.mjs
import { brotliDecompressSync, constants, crc32 } from 'node:zlib';
import { writeFileSync } from 'node:fs';

const NDBITS = [0, 0, 0, 0, 10, 10, 11, 11, 10, 10, 10, 10, 10, 9, 9, 8, 7, 7, 8, 7, 7, 6, 6, 5, 5];

class Bits {
  constructor() { this.b = []; this.n = 0; }
  put(v, n) { for (let i = 0; i < n; i++, this.n++) { if (this.n % 8 === 0) this.b.push(0); if (Math.floor(v / 2 ** i) % 2) this.b[this.b.length - 1] |= 1 << (this.n % 8); } }
}
const COPY = [[2, 0], [3, 0], [4, 0], [5, 0], [6, 0], [7, 0], [8, 0], [9, 0], [10, 1], [12, 1], [14, 2], [18, 2], [22, 3], [30, 3]];

/** The word `id` of length `len`, in a stream whose only part gives `out` bytes; null = the decoder refuses. */
function ask(len, id, out) {
  const w = new Bits();
  w.put(0, 1); // WBITS = 16
  w.put(1, 1); w.put(0, 1); // last, not empty
  w.put(0, 2); w.put(out - 1, 16); // MLEN, 4 nibbles
  w.put(0, 1); w.put(0, 1); w.put(0, 1); // one type of blocks of each kind
  w.put(0, 2); w.put(0, 4); // NPOSTFIX, NDIRECT
  w.put(0, 2); // the context mode
  w.put(0, 1); w.put(0, 1); // one tree each
  const one = (s, bits) => { w.put(1, 2); w.put(0, 2); w.put(s, bits); };
  one(0, 8);
  const c = COPY.findLastIndex((x) => x[0] <= len), cell = c < 8 ? 2 : 3; // insert 0–7, copy 0–7 or 8–15
  one(cell * 64 + (c & 7), 10);
  // The distance: nothing came out yet, so 1 + id is already past the end.
  const d = id + 1;
  let n = 1, code, extra;
  for (code = 0; ; code++) {
    n = 1 + (code >> 1);
    const offset = ((2 + (code & 1)) * 2 ** n) - 4;
    extra = d - 1 - offset;
    if (extra < 2 ** n) break;
  }
  one(16 + code, 6);
  w.put(len - COPY[c][0], COPY[c][1]);
  w.put(extra, n);
  try { const r = brotliDecompressSync(Buffer.from(w.b)); return r.length === out ? r : null; } catch { return null; }
}

const all = [];
for (let len = 4; len <= 24; len++) for (let i = 0; i < 2 ** NDBITS[len]; i++) {
  const r = ask(len, i, len);
  if (r === null) throw new Error(`word ${len} ${i}`);
  all.push(r);
}
const dict = Buffer.concat(all);
if (dict.length !== 122784 || crc32(dict) !== 0x5136cb04) throw new Error(`size ${dict.length}, CRC ${crc32(dict).toString(16)}`);
writeFileSync(new URL('../src/brotli_dictionar.bin', import.meta.url), dict);

// What each transform does, from what it makes of a few words of lower-case letters.
const len = 10, words = [];
for (let i = 0; i < 1024 && words.length < 4; i++) { const t = all[[4, 5, 6, 7, 8, 9].reduce((a, l) => a + 2 ** NDBITS[l], 0) + i].toString('latin1'); if (/^[a-z]{10}$/.test(t) && new Set(t).size > 6) words.push([i, t]); }
const up = (t) => t[0].toUpperCase() + t.slice(1), rows = [];
for (let t = 0; t <= 121; t++) {
  const got = words.map(([i]) => { for (let n = 1; n < 40; n++) { const r = ask(len, t * 1024 + i, n); if (r) return r.toString('latin1'); } return null; });
  if (got[0] === null) { console.error(`transform ${t}: none`); continue; }
  const kinds = [['Same', (x) => x], ['First', up], ['All', (x) => x.toUpperCase()]];
  for (let n = 1; n <= 9; n++) kinds.push([`SkipFirst(${n})`, (x) => x.slice(n)], [`SkipLast(${n})`, (x) => x.slice(0, -n)]);
  let found = null;
  for (const [name, f] of kinds) {
    const i = got[0].indexOf(f(words[0][1]));
    if (i < 0) continue;
    const a = got[0].slice(0, i), b = got[0].slice(i + f(words[0][1]).length);
    if (got.every((g, k) => g === a + f(words[k][1]) + b) && (found === null || a.length + b.length < found[1].length + found[2].length)) found = [name, a, b];
  }
  if (found === null) throw new Error(`transform ${t}: ${got}`);
  rows.push(`    (${JSON.stringify(found[1]).replace(/\\u00([0-9a-f]{2})/g, '\\x$1').replace(/\u00a0|\u00c2/g, (c) => `\\x${c.charCodeAt(0).toString(16)}`)}, ${found[0]}, ${JSON.stringify(found[2])}),`);
}
console.log(rows.join('\n'));
