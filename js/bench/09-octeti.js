// Typed arrays and integer arithmetic: CRC-32, an image blur, a small hash.
(function () {
  const T = new Uint32Array(256);
  for (let i = 0; i < 256; i++) { let c = i; for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1; T[i] = c >>> 0; }
  const buf = new Uint8Array(120000);
  for (let i = 0; i < buf.length; i++) buf[i] = (i * 31 + 7) & 255;
  let crc = -1;
  for (let i = 0; i < buf.length; i++) crc = T[(crc ^ buf[i]) & 255] ^ (crc >>> 8);
  crc = (crc ^ -1) >>> 0;
  const W = 160, H = 120, src = new Uint8ClampedArray(W * H), dst = new Uint8ClampedArray(W * H);
  for (let i = 0; i < src.length; i++) src[i] = (i * 13) % 256;
  for (let y = 1; y < H - 1; y++) for (let x = 1; x < W - 1; x++) { const p = y * W + x; dst[p] = (src[p - 1] + src[p] * 4 + src[p + 1] + src[p - W] + src[p + W]) >> 3; }
  let h = 0x811c9dc5;
  for (let i = 0; i < dst.length; i++) { h ^= dst[i]; h = Math.imul(h, 16777619); }
  if (crc === 0 || (h >>> 0) === 0) throw new Error('bytes');
})();
