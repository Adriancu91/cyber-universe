#!/usr/bin/env python3
"""P6-481 (C-198 step 1.5): a KGR1 model with the REAL sizes of #513 and a file as big as its (374 MiB, F32), for the
QEMU test of Kronos's notes (scenario `kronos-note-mare`).

Why: every other test model is tiny (context 32 / 64), so no test ever asked the engine for the memory a real window
takes (512 positions x 16 384 tokens x 4 bytes = 32 MiB of logits alone); the workstation did, on 15 December.
Sizes as #513: embedding 768, 12 heads, context 512, vocabulary 16 384, the real tokenizer (taken from
tests/kronos/mic_f32.kgr). The file holds the tensors of 12 layers; `n_straturi` says how many the engine computes
(default 1: under QEMU without acceleration a window of 12 layers takes many minutes; the working memory of a window does
not depend on the number of layers).

The weights are pseudo-random multiples of 2^-13 made with integers only, so every machine writes the same bytes; only the
standard library is needed (CI and the TUF have no numpy).

    tools/kgr-mare.py <tests/kronos/mic_f32.kgr> <out.kgr> [layers computed] [layers in the file]
writes <out.kgr> and <out.kgr>.sha256.

P6-642 (C-210 A5, L-5): the layers in the file can be 16 (the shape of #513 grown with `--mareste-16`: 16 x 768,
126 383 616 weights, a file of 482 MiB), for the scenario `kronos-note-mare-16` (tests/lungi.txt). With 12 (the default)
the bytes are those of P6-481.
"""
import array
import hashlib
import random
import struct
import sys

EMB, HEADS, CONTEXT, VOCAB = 768, 12, 512, 16384
PERIOD = 65521  # a prime: the rows of a matrix never start at the same place of the block


def text(s):
    b = s.encode("utf-8")
    return struct.pack("<Q", len(b)) + b


def tokenizer_of(path):
    d = open(path, "rb").read()
    (_, nkv, _), p = struct.unpack_from("<IQQ", d, 4), 24
    for _ in range(nkv):
        (n,) = struct.unpack_from("<Q", d, p)
        name = d[p + 8 : p + 8 + n]
        p += 8 + n
        (kind,) = struct.unpack_from("<I", d, p)
        p += 4
        (n,) = struct.unpack_from("<Q", d, p)
        p += 8
        if kind == 3:
            if name == b"tokenizer.bpe":
                return d[p : p + n].decode("utf-8")
            p += n
    sys.exit("lipseste tokenizer.bpe")


def shapes(layers_in_file):
    e = EMB
    yield "emb_token.weight", (VOCAB, e)
    yield "emb_pozitie.weight", (CONTEXT, e)
    for i in range(layers_in_file):
        p = f"straturi.{i}."
        yield p + "ln1.weight", (e,)
        yield p + "ln1.bias", (e,)
        yield p + "atentie.in_proj_weight", (3 * e, e)
        yield p + "atentie.in_proj_bias", (3 * e,)
        yield p + "atentie.out_proj.weight", (e, e)
        yield p + "atentie.out_proj.bias", (e,)
        yield p + "ln2.weight", (e,)
        yield p + "ln2.bias", (e,)
        yield p + "mlp.0.weight", (4 * e, e)
        yield p + "mlp.0.bias", (4 * e,)
        yield p + "mlp.2.weight", (e, 4 * e)
        yield p + "mlp.2.bias", (e,)
    yield "ln.weight", (e,)
    yield "ln.bias", (e,)


def main():
    src, dst = sys.argv[1], sys.argv[2]
    layers = int(sys.argv[3]) if len(sys.argv) > 3 else 1
    in_file = int(sys.argv[4]) if len(sys.argv) > 4 else 12
    if not 1 <= layers <= in_file:
        sys.exit("straturi calculate %d: trebuie intre 1 si %d (cate sunt in fisier)" % (layers, in_file))
    rng = random.Random(481)
    # Sum of 4 uniform integers in [-256, 255], as multiples of 2^-13: standard deviation ~0.036.
    units = [sum(rng.getrandbits(9) - 256 for _ in range(4)) for _ in range(PERIOD)]

    def block(one):
        a = array.array("f", [(1.0 if one else 0.0) + u / 8192 for u in units])
        if sys.byteorder != "little":
            a.byteswap()
        return a.tobytes()

    plain, around_one = block(False), block(True)
    kv = [("arhitectura", 3, "kronos_gpt"), ("fel", 3, "f32")]
    # The `sursa` the OS writes in the models it trained (kernel/src/shell/antrenare_model513.rs, `model_sursa`).
    kv += [("sursa", 3, "antrenat in OS: #513 pe placa, 481 pasi (model de proba, greutati la intamplare); P6-432")]
    kv += [("n_straturi", 1, layers), ("n_capete", 1, HEADS), ("n_emb", 1, EMB), ("context", 1, CONTEXT), ("vocabular", 1, VOCAB)]
    kv += [("ln_eps", 2, 1e-5), ("cap_legat", 1, 1), ("tokenizer.bpe", 3, tokenizer_of(src))]
    meta, off = [], 0
    for name, shape in shapes(in_file):
        n = 4
        for d in shape:
            n *= d
        meta.append((name, shape, off, n))
        off += n + (-n) % 32
    head = b"KGR1" + struct.pack("<IQQ", 1, len(kv), len(meta))
    for k, f, val in kv:
        head += text(k) + struct.pack("<I", f)
        head += {1: lambda v: struct.pack("<q", v), 2: lambda v: struct.pack("<d", v), 3: text}[f](val)
    for name, shape, o, _ in meta:
        head += text(name) + struct.pack("<I", len(shape)) + struct.pack("<%dQ" % len(shape), *shape)
        head += struct.pack("<IQ", 0, o)
    head += b"\0" * ((-len(head)) % 32)
    sha = hashlib.sha256()
    with open(dst, "wb") as f:

        def put(b):
            f.write(b)
            sha.update(b)

        put(head)
        for i, (name, _, _, n) in enumerate(meta):
            b = around_one if name.endswith(("ln1.weight", "ln2.weight", "ln.weight")) else plain
            start = (i * 7919 % PERIOD) * 4  # every tensor starts somewhere else in the block
            put((b[start:] + b[:start]) * (n // len(b)) + (b[start:] + b[:start])[: n % len(b)])
            put(b"\0" * ((-n) % 32))
    with open(dst + ".sha256", "w") as f:
        f.write(sha.hexdigest() + "\n")
    print(dst, sha.hexdigest())


if __name__ == "__main__":
    main()
