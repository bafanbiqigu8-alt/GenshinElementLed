import numpy as np, mmap
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb')
mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x500_0000_1000
n = len(mm)
Q = np.frombuffer(mm, dtype=np.uint64)
m = len(Q)
print("qwords", m)
vals = Q[4:]
idx = np.nonzero((vals >= BASE) & (vals < BASE + n))[0]
print("cands pointing inside region:", len(idx))
hits = []
for i in idx:
    v = int(Q[i+4]); off = v - BASE
    if off + 1 >= n: continue
    b0 = mm[off]
    if not (65 <= b0 <= 90 or 97 <= b0 <= 122 or b0 == 95): continue
    e = mm.find(b'\0', off, off+64)
    if e < 0 or e - off < 2: continue
    s = mm[off:e]
    if all(32 <= c < 127 for c in s):
        hits.append((int(i*8), v, s.decode()))
print("ident-like hits:", len(hits))
for h in hits[:40]:
    print("  off=0x%X nameptr=0x%X name=%s" % (h[0], h[1], h[2]))
from collections import Counter
c = Counter(h[0]>>20 for h in hits)
print("hits per MB:", sorted(c.items())[:60])

