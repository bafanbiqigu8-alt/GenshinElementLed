import numpy as np, mmap, struct
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n = len(mm)
Q = np.frombuffer(mm, dtype=np.uint64); m = len(Q)
def name_at(off):
    if off < 0 or off+1 >= n: return None
    b0 = mm[off]
    if not (65 <= b0 <= 90 or 97 <= b0 <= 122 or b0 == 95): return None
    e = mm.find(b'\0', off, off+64)
    if e < 0 or e-off < 2: return None
    s = mm[off:e]
    if all(32 <= c < 127 for c in s): return s.decode()
    return None
# find named class records
targets = {"Object","EntityActor","TeamManager","EntityManager","AvatarManager","LocalAvatar","VCBaseCombat","BaseEntity","AvatarData","Avatar"}
found = {}
vals = Q[4:]
idx = np.nonzero((vals >= BASE) & (vals < BASE + n))[0]
for i in idx:
    v = int(Q[i+4]); nm = name_at(v - BASE)
    if nm in targets:
        found.setdefault(nm, []).append(int(i*8))
for k in targets:
    print(k, [hex(x) for x in found.get(k, [])][:8])
def dumpq(off, nq=40):
    for k in range(nq):
        v = int(Q[off//8 + k])
        extra = ""
        if BASE <= v < BASE+n:
            nm = name_at(v-BASE)
            if nm: extra = ' -> "%s"' % nm
        print("  +0x%03X: %016X%s" % (k*8, v, extra))
print("=== EntityActor record ===")
dumpq(0x1767A98, 36)
