#!/usr/bin/env python3
"""P6-TUF-92: the test pictures of tools/imagini-host (made here, with PIL; nothing downloaded). For every file X it
writes X and X.rgb = PIL's decoding (width, height as 2 x u16 LE, then RGB bytes), the reference of `cargo test`."""
import os, struct, sys, zlib
from PIL import Image, ImageDraw

D = os.path.join(os.path.dirname(os.path.abspath(__file__)), "date")

def picture(w=101, h=67):
    im = Image.new("RGB", (w, h))
    px = im.load()
    for y in range(h):
        for x in range(w):
            px[x, y] = ((x * 255) // (w - 1), (y * 255) // (h - 1), ((x + y) * 3) % 256)
    d = ImageDraw.Draw(im)
    d.ellipse((10, 8, 50, 48), fill=(250, 240, 40), outline=(10, 10, 10))
    d.rectangle((60, 20, 95, 60), fill=(20, 60, 200))
    d.line((0, h - 1, w - 1, 0), fill=(255, 255, 255), width=3)
    return im

def ref(name):
    im = Image.open(os.path.join(D, name)).convert("RGB")
    with open(os.path.join(D, name + ".rgb"), "wb") as f:
        f.write(struct.pack("<HH", *im.size) + im.tobytes())

def png_adam7(im, path, mode):
    """An interlaced PNG written by hand (PIL cannot): the seven Adam7 passes, rows filtered in turn with Sub, Up,
    Average and Paeth so all filters are used."""
    w, h = im.size
    ch = {"RGB": 3, "RGBA": 4, "L": 1}[mode]
    src = im.convert(mode).tobytes()
    def px(x, y):
        return src[(y * w + x) * ch:(y * w + x + 1) * ch]
    def paeth(a, b, c):
        p = a + b - c
        pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
        return a if pa <= pb and pa <= pc else (b if pb <= pc else c)
    out = b""
    for (x0, y0, dx, dy) in [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)]:
        xs, ys = list(range(x0, w, dx)), list(range(y0, h, dy))
        if not xs or not ys:
            continue
        prev = bytes(len(xs) * ch)
        for n, y in enumerate(ys):
            row = b"".join(px(x, y) for x in xs)
            f = n % 5
            enc = bytearray()
            for i, v in enumerate(row):
                a = row[i - ch] if i >= ch else 0
                b = prev[i]
                c = prev[i - ch] if i >= ch else 0
                pred = [0, a, b, (a + b) // 2, paeth(a, b, c)][f]
                enc.append((v - pred) & 255)
            out += bytes([f]) + bytes(enc)
            prev = row
    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    ctype = {"RGB": 2, "RGBA": 6, "L": 0}[mode]
    data = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, ctype, 0, 0, 1)) + chunk(b"IDAT", zlib.compress(out)) + chunk(b"IEND", b"")
    open(path, "wb").write(data)

def main():
    os.makedirs(D, exist_ok=True)
    im = picture()
    im.save(os.path.join(D, "secvential.jpg"), quality=85)
    im.save(os.path.join(D, "progresiv.jpg"), quality=85, progressive=True)
    im.save(os.path.join(D, "progresiv-444.jpg"), quality=90, progressive=True, subsampling=0)
    im.convert("L").save(os.path.join(D, "progresiv-gri.jpg"), quality=80, progressive=True)
    picture(333, 211).save(os.path.join(D, "progresiv-mare.jpg"), quality=75, progressive=True)
    for n in ["secvential.jpg", "progresiv.jpg", "progresiv-444.jpg", "progresiv-gri.jpg", "progresiv-mare.jpg"]:
        ref(n)
    # PNG: interlaced (Adam7), RGB, grey and RGBA (over white), including sizes not a multiple of 8.
    png_adam7(im, os.path.join(D, "adam7.png"), "RGB")
    png_adam7(picture(7, 5), os.path.join(D, "adam7-mic.png"), "L")
    rgba = picture(50, 30).convert("RGBA")
    rgba.putalpha(Image.linear_gradient("L").resize((50, 30)))
    png_adam7(rgba, os.path.join(D, "adam7-alfa.png"), "RGBA")
    for n in ["adam7.png", "adam7-mic.png"]:
        ref(n)
    a = Image.open(os.path.join(D, "adam7-alfa.png"))
    white = Image.new("RGBA", a.size, (255, 255, 255, 255))
    white.alpha_composite(a)
    with open(os.path.join(D, "adam7-alfa.png.rgb"), "wb") as f:
        f.write(struct.pack("<HH", *a.size) + white.convert("RGB").tobytes())
    # WebP lossless: a photo-like picture (predictor + colour transforms), few colours (colour indexing), alpha, a
    # larger one (prefix groups by region), and every compression effort (method 0..6).
    im.save(os.path.join(D, "vp8l.webp"), lossless=True)
    im.quantize(12).convert("RGB").save(os.path.join(D, "vp8l-paleta.webp"), lossless=True)
    im.quantize(2).convert("RGB").save(os.path.join(D, "vp8l-2culori.webp"), lossless=True)
    picture(333, 211).save(os.path.join(D, "vp8l-mare.webp"), lossless=True, method=6)
    picture(64, 40).save(os.path.join(D, "vp8l-m0.webp"), lossless=True, method=0)
    noisy = picture(160, 120)
    px, seed = noisy.load(), 12345
    for y in range(120):
        for x in range(160):
            seed = (seed * 1103515245 + 12345) & 0x7FFFFFFF
            r, g, b = px[x, y]
            n = seed >> 16
            px[x, y] = ((r + n % 41) % 256, (g + n % 23) % 256, (b + n % 67) % 256)
    noisy.save(os.path.join(D, "vp8l-zgomot.webp"), lossless=True, method=4)
    for n in ["vp8l.webp", "vp8l-paleta.webp", "vp8l-2culori.webp", "vp8l-mare.webp", "vp8l-m0.webp", "vp8l-zgomot.webp"]:
        ref(n)
    rgba.save(os.path.join(D, "vp8l-alfa.webp"), lossless=True)
    a = Image.open(os.path.join(D, "vp8l-alfa.webp")).convert("RGBA")
    white = Image.new("RGBA", a.size, (255, 255, 255, 255))
    white.alpha_composite(a)
    with open(os.path.join(D, "vp8l-alfa.webp.rgb"), "wb") as f:
        f.write(struct.pack("<HH", *a.size) + white.convert("RGB").tobytes())
    # Lossy WebP (VP8): ordinary, very low quality (strong loop filter, B_PRED and 16x16 modes), large, noisy (many
    # tokens), tiny with odd sides, and with an alpha plane (composited over white like the lossless one).
    im.save(os.path.join(D, "vp8.webp"), quality=80)
    im.save(os.path.join(D, "vp8-q10.webp"), quality=10)
    picture(333, 211).save(os.path.join(D, "vp8-mare.webp"), quality=75, method=6)
    noisy.save(os.path.join(D, "vp8-zgomot.webp"), quality=95)
    picture(7, 5).save(os.path.join(D, "vp8-mic.webp"), quality=50)
    for n in ["vp8.webp", "vp8-q10.webp", "vp8-mare.webp", "vp8-zgomot.webp", "vp8-mic.webp"]:
        ref(n)
    rgba.save(os.path.join(D, "vp8-alfa.webp"), quality=80)
    a = Image.open(os.path.join(D, "vp8-alfa.webp")).convert("RGBA")
    white = Image.new("RGBA", a.size, (255, 255, 255, 255))
    white.alpha_composite(a)
    with open(os.path.join(D, "vp8-alfa.webp.rgb"), "wb") as f:
        f.write(struct.pack("<HH", *a.size) + white.convert("RGB").tobytes())
    # GIF: 256 colours, 16 colours, interlaced, transparent (over white), two frames (only the first is shown), a frame
    # smaller than the screen.
    im.quantize(256).save(os.path.join(D, "culori256.gif"))
    im.quantize(16).save(os.path.join(D, "culori16.gif"), interlace=True)
    t = im.quantize(32)
    t.save(os.path.join(D, "transparent.gif"), transparency=0)
    f2 = picture().transpose(Image.FLIP_LEFT_RIGHT).quantize(64)
    im.quantize(64).save(os.path.join(D, "animat.gif"), save_all=True, append_images=[f2], duration=200, loop=0)
    for n in ["culori256.gif", "culori16.gif", "animat.gif"]:
        ref(n)
    # The transparent one: PIL's palette pixels with colour 0 as white.
    p = Image.open(os.path.join(D, "transparent.gif"))
    rgb = p.convert("RGB")
    px, ix = rgb.load(), p.load()
    for y in range(p.size[1]):
        for x in range(p.size[0]):
            if ix[x, y] == 0:
                px[x, y] = (255, 255, 255)
    with open(os.path.join(D, "transparent.gif.rgb"), "wb") as f:
        f.write(struct.pack("<HH", *p.size) + rgb.tobytes())

if __name__ == "__main__":
    main()
