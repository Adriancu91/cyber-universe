# The different lines of all the gestures, gathered by kind: python3 diferente.py <OUT> [names]
import sys, difflib, re, collections, os
out = sys.argv[1]; names = sys.argv[2:] or sorted(f[:-4] for f in os.listdir(out) if f.endswith('.noi'))
full = len(sys.argv) > 2; kinds = collections.defaultdict(list)
for n in names:
    a, b = (open(f'{out}/{n}.{e}', encoding='utf8').read().split('\n') for e in ('chromium', 'noi'))
    step = ''
    for l in difflib.ndiff(a, b):
        if l[2:].startswith('>'): step = l[4:]
        if l[0] in '+-':
            if full: print(f'{n} [{step}] {l[0]} {l[6:][:260]}')
            else: kinds[(l[0], re.sub(r'#\w+|\d+|"[^"]*"', '·', l[6:])[:70])].append(f'{n}[{step}]')
for (s, k), v in sorted(kinds.items(), key=lambda x: -len(x[1])): print(f'{len(v):4} {"lipsește la noi" if s == "-" else "în plus la noi "} {k}   ← {", ".join(v[:3])}')
