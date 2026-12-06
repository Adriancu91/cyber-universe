#!/usr/bin/env python3
"""P6-TUF-71 (coada #69): the small pictures of the help pages, from the QEMU screenshots of the tests.
For every help page (boot/initrd/ajutor/<page>.txt) whose tool has a test screenshot (tests/screens/<x>.png), writes
boot/initrd/ajutor/capturi/<page>.png: the screenshot cut to the window of the tool (the area that is not the plain
desktop background, when that is a window and not the whole screen) and scaled to fit 400 x 250, in 64 colours (small files: they go in the
initrd). `ajutor` shows it under the page's text. Run again after the screenshots change. Pillow is only a tool of the
lab (the pictures are data); the OS decodes them with its own png.rs."""
import os, sys
from PIL import Image, ImageChops

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PAGES = os.path.join(ROOT, "boot/initrd/ajutor")
SCREENS = os.path.join(ROOT, "tests/screens")
OUT = os.path.join(PAGES, "capturi")
BOX = (400, 250)
# Pages whose screenshot has another name than the page (the rest: the same name).
OTHER = {"ajutor": "ajutor", "claude": "claude-app", "drepturi": "drepturi-setari", "editor": "editor2",
         "fisiere": "files-usb", "kronos": "kronos-fereastra", "retea": "retea-setari", "aspect": "teme",
         "terminal": "terminal2", "taste": "diacritice", "actualizari": "repornire", "web": "web-imagine",
         "module": "sysapps", "player": "player", "setari": "setari",
         "lansator": "cautare-globala", "mutare-setari": "setari-mutare", "jocuri": "sah"}

# Pages about the whole screen: never cut.
WHOLE = {"desktop", "aspect", "prima-pornire"}


def window_box(img):
    """The bounding box of what is not the desktop's plain background (its colour = the top left pixel), without the
    bar at the bottom, with a small margin; None when it is too small or (nearly) the whole screen."""
    w, h = img.size
    top = img.crop((0, 0, w, h - 40))
    plain = Image.new("RGB", top.size, img.getpixel((2, 2)))
    diff = ImageChops.difference(top, plain).convert("L").point(lambda v: 255 if v > 12 else 0).getbbox()
    if not diff:
        return None
    x0, y0, x1, y1 = diff
    if (x1 - x0) * (y1 - y0) < 0.04 * w * h or (x1 - x0) * (y1 - y0) > 0.92 * w * h:
        return None
    m = 6
    return (max(0, x0 - m), max(0, y0 - m), min(w, x1 + m), min(h, y1 + m))


def main():
    os.makedirs(OUT, exist_ok=True)
    made, missing = [], []
    for name in sorted(os.listdir(PAGES)):
        if not name.endswith(".txt"):
            continue
        page = name[:-4]
        shot = os.path.join(SCREENS, OTHER.get(page, page) + ".png")
        if not os.path.exists(shot):
            missing.append(page)
            continue
        img = Image.open(shot).convert("RGB")
        box = None if page in WHOLE else window_box(img)
        if box:
            img = img.crop(box)
        img.thumbnail(BOX, Image.LANCZOS)
        img = img.quantize(colors=64, method=Image.MEDIANCUT, dither=Image.Dither.NONE)
        img.save(os.path.join(OUT, page + ".png"), optimize=True)
        made.append(page)
    total = sum(os.path.getsize(os.path.join(OUT, f)) for f in os.listdir(OUT))
    print(f"capturi: {len(made)} pagini cu captura ({total // 1024} KiB), fara: {' '.join(missing) or '-'}")


if __name__ == "__main__":
    sys.exit(main())
