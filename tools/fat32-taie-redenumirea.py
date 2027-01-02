#!/usr/bin/env python3
"""P6-765 (RO92-1) test helper: leave on a FAT32 image the state of a rename `<name>.part` -> `<name>` cut by a power
loss (`fat32::rename`): the entry `<name>` (made before, empty, by mtools) gets the cluster chain of `<name>.part`, with
size 0 (stage 1: cut right after the new entry was added) or the size of `.part` (stage 2: cut before the old name went).

usage: fat32-taie-redenumirea.py IMG OFFSET DIR NAME STAGE
  IMG image file, OFFSET byte offset of the FAT32 volume, DIR folder under the root (one level), NAME the new name.
"""
import struct
import sys


def main():
    img, off, folder, name, stage = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4], int(sys.argv[5])
    with open(img, "r+b") as f:
        def rd(pos, n):
            f.seek(off + pos)
            return f.read(n)

        bs = rd(0, 512)
        bps, spc = struct.unpack_from("<HB", bs, 11)
        reserved, nfats = struct.unpack_from("<HB", bs, 14)
        fatsz = struct.unpack_from("<I", bs, 36)[0]
        root = struct.unpack_from("<I", bs, 44)[0]
        csize = bps * spc
        data = (reserved + nfats * fatsz) * bps

        def nxt(c):
            return struct.unpack("<I", rd(reserved * bps + 4 * c, 4))[0] & 0x0FFFFFFF

        def entries(cl):
            """(absolute position, long name, 32-byte short entry) of each file in the folder starting at cluster cl."""
            out, lfn = [], {}
            while 2 <= cl < 0x0FFFFFF8:
                base = data + (cl - 2) * csize
                for i in range(0, csize, 32):
                    e = rd(base + i, 32)
                    if e[0] == 0:
                        return out
                    if e[0] == 0xE5:
                        lfn = {}
                        continue
                    if e[11] == 0x0F:
                        seq = e[0] & 0x1F
                        part = e[1:11] + e[14:26] + e[28:32]
                        lfn[seq] = part.decode("utf-16-le", "replace")
                        continue
                    long = "".join(lfn[k] for k in sorted(lfn)).split("\x00")[0] if lfn else None
                    lfn = {}
                    short = e[:8].decode("latin-1").rstrip() + ("." + e[8:11].decode("latin-1").rstrip() if e[8:11].strip() else "")
                    out.append((base + i, long or short, e))
                cl = nxt(cl)
            return out

        def find(cl, n):
            for pos, nm, e in entries(cl):
                if nm.lower() == n.lower():
                    return pos, e
            sys.exit(f"fat32-taie-redenumirea: nu gasesc {n}")

        _, d = find(root, folder)
        dcl = (struct.unpack_from("<H", d, 20)[0] << 16) | struct.unpack_from("<H", d, 26)[0]
        _, p = find(dcl, name + ".part")
        pos, t = find(dcl, name)
        if struct.unpack_from("<I", t, 28)[0] != 0:
            sys.exit(f"fat32-taie-redenumirea: {name} nu e gol")
        size = struct.unpack_from("<I", p, 28)[0] if stage == 2 else 0
        t = bytearray(t)
        t[20:22], t[26:28], t[28:32] = p[20:22], p[26:28], struct.pack("<I", size)
        f.seek(off + pos)
        f.write(bytes(t))
    print(f"fat32-taie-redenumirea: {folder}/{name} = lantul lui {name}.part, marimea {size} (treapta {stage})")


if __name__ == "__main__":
    main()
