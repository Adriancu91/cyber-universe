#!/usr/bin/env python3
"""P6-TUF-92: the test pictures of tools/imagini-host (made here, with PIL; nothing downloaded). For every file X it
writes X and X.rgb = PIL's decoding (width, height as 2 x u16 LE, then RGB bytes), the reference of `cargo test`."""
import os, struct, sys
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

if __name__ == "__main__":
    main()
