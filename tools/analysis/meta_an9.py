import mmap, struct, numpy as np
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
Q = np.frombuffer(mm, dtype=np.uint64)
def dump(off, ln):
    for k in range(0, ln, 16):
        a = int(Q[(off+k)//8]); b = int(Q[(off+k)//8+1])
        print("  +0x%03X: %016X %016X" % (k, a, b))
print("=== Boolean 0x106A0E8 (len 0x198) ===")
dump(0x106A0E8, 0x198)
