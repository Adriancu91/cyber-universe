// Classes: inheritance, super calls, getters / setters, private fields, polymorphic calls.
class Shape { constructor(n) { this.name = n; } area() { return 0; } describe() { return this.area() + 1; } get big() { return this.area() > 50; } }
class Rect extends Shape { constructor(w, h) { super('rect'); this.w = w; this.h = h; } area() { return this.w * this.h; } }
class Square extends Rect { constructor(s) { super(s, s); } describe() { return super.describe() + 1; } }
class Circle extends Shape { #r; constructor(r) { super('circle'); this.#r = r; } area() { return 3 * this.#r * this.#r; } get r() { return this.#r; } set r(v) { this.#r = v; } }
(function () {
  let s = 0, big = 0;
  const shapes = [];
  for (let i = 0; i < 15000; i++) shapes.push(i % 3 === 0 ? new Rect(i % 10, 7) : i % 3 === 1 ? new Square(i % 12) : new Circle(i % 6));
  for (let k = 0; k < 6; k++) for (const sh of shapes) { s += sh.describe(); if (sh.big) big++; if (sh instanceof Circle) sh.r = sh.r + 0; }
  if (s <= 0 || big <= 0) throw new Error('shapes');
})();
