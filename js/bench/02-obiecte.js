// Objects with a fixed shape: an n-body style simulation.
function Body(x, y, z, vx, vy, vz, mass) { this.x = x; this.y = y; this.z = z; this.vx = vx; this.vy = vy; this.vz = vz; this.mass = mass; }
function energy(bs) {
  let e = 0;
  for (let i = 0; i < bs.length; i++) {
    const b = bs[i];
    e += 0.5 * b.mass * (b.vx * b.vx + b.vy * b.vy + b.vz * b.vz);
    for (let j = i + 1; j < bs.length; j++) {
      const c = bs[j], dx = b.x - c.x, dy = b.y - c.y, dz = b.z - c.z;
      e -= (b.mass * c.mass) / Math.sqrt(dx * dx + dy * dy + dz * dz);
    }
  }
  return e;
}
function advance(bs, dt) {
  const n = bs.length;
  for (let i = 0; i < n; i++) {
    const b = bs[i];
    for (let j = i + 1; j < n; j++) {
      const c = bs[j], dx = b.x - c.x, dy = b.y - c.y, dz = b.z - c.z;
      const d2 = dx * dx + dy * dy + dz * dz, mag = dt / (d2 * Math.sqrt(d2));
      b.vx -= dx * c.mass * mag; b.vy -= dy * c.mass * mag; b.vz -= dz * c.mass * mag;
      c.vx += dx * b.mass * mag; c.vy += dy * b.mass * mag; c.vz += dz * b.mass * mag;
    }
  }
  for (let i = 0; i < n; i++) { const b = bs[i]; b.x += dt * b.vx; b.y += dt * b.vy; b.z += dt * b.vz; }
}
(function () {
  const bs = [new Body(0, 0, 0, 0, 0, 0, 40), new Body(5, -1, 0, 0.5, 2.5, 0, 0.04), new Body(8, 4, -0.5, -1, 1.8, 0, 0.01), new Body(13, -15, -0.2, 1, 0.8, 0, 0.002), new Body(15, -26, 0.2, 1, 0.6, 0, 0.002)];
  const e0 = energy(bs);
  for (let i = 0; i < 4000; i++) advance(bs, 0.001);
  if (Math.abs(energy(bs) - e0) > 0.01) throw new Error('energy ' + e0 + ' ' + energy(bs));
})();
