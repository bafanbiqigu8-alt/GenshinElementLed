import numpy as np, mmap, collections, json, time
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n = len(mm)
Q = np.frombuffer(mm, dtype=np.uint64); m = len(Q)
vals = Q[4:]
idx = np.nonzero((vals >= BASE) & (vals < BASE + n))[0]
print("cands", len(idx))
hits = []
for i in idx:
    v = int(Q[i+4]); off = v - BASE
    if off + 1 >= n: continue
    b0 = mm[off]
    if not (65 <= b0 <= 90 or 97 <= b0 <= 122 or b0 == 95): continue
    e = mm.find(b'\0', off, off+96)
    if e < 0 or e - off < 2: continue
    s = mm[off:e]
    if all(32 <= c < 127 for c in s):
        hits.append((int(i*8), v, s.decode()))
print("hits", len(hits), "unique names", len(set(h[2] for h in hits)))
json.dump(hits, open(r"D:\GenshinElementLed\tmp\klass_hits.json","w"))
kw = ["Entity","Team","Avatar","Manager","World","Player","Actor","Character","Local","EntityActor","Module"]
for k in kw:
    names = [h for h in hits if k in h[2]]
    print("== %s: %d records, unique %d" % (k, len(names), len(set(x[2] for x in names))))
    for h in names[:25]:
        print("   off=0x%X %s" % (h[0], h[2]))
