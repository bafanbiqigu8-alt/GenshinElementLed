import mmap, struct, numpy as np
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
Q = np.frombuffer(mm, dtype=np.uint64)
def name_at(off):
    if off < 0 or off+1 >= n: return None
    b0 = mm[off]
    if not (65 <= b0 <= 90 or 97 <= b0 <= 122 or b0 == 95): return None
    e = mm.find(b'\0', off, off+64)
    if e < 0 or e-off < 2: return None
    s = mm[off:e]
    if all(32 <= c < 127 for c in s): return s.decode()
    return None
def dumpq(off, nq):
    for k in range(nq):
        v = int(Q[off//8 + k])
        extra = ""
        if BASE <= v < BASE+n:
            nm = name_at(v-BASE)
            if nm: extra = ' -> "%s"' % nm
        print("  +0x%03X: %016X%s" % (k*8, v, extra))
print("=== Object record 0x1069a78 ===")
dumpq(0x1069a78, 20)
print("=== Avatar record 0x6a25f48 ===")
dumpq(0x6a25f48, 20)
