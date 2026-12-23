import mmap, struct, numpy as np, json
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
hits = json.load(open(r"D:\GenshinElementLed\tmp\klass_hits.json"))
byoff = {h[0]: h[2] for h in hits}
offs = sorted(byoff)
import bisect
def next_off(off):
    i = bisect.bisect_right(offs, off)
    return offs[i] if i < len(offs) else None
def show(name, off):
    no = next_off(off)
    print("=== %s @0x%X next@0x%X size=0x%X ===" % (name, off, no, no-off))
    b = mm[off:off+0x80]
    u32 = struct.unpack_from('<32I', b, 0)
    print("  u32:", " ".join("%08X"%x for x in u32[:12]))
    print("  u32@30:", " ".join("%08X"%x for x in u32[12:24]))
    print("  u32@60:", " ".join("%08X"%x for x in u32[24:32]))
    # count code ptrs after 0x80
    k = 0
    while True:
        a = off + 0x80 + k*8
        if a+8 > no: break
        v = struct.unpack_from('<Q', mm, a)[0]
        if 0x7FF600000000 <= v <= 0x7FFFFFFFFFFF: k += 1
        else: break
    print("  codeptrs@0x80:", k, " tail@0x%X" % (0x80 + k*8))
    t = 0x80 + k*8
    print("  tail qwords:", " ".join("%016X"%struct.unpack_from('<Q', mm, off+t+j*8)[0] for j in range(min(10,(no-off-t)//8))))
for nm, off in [("Boolean",0x106A0E8),("Void",0x1069F08),("Byte",0x106A278),("SByte",0x106A410),("Int32",0x106A8D8),("Object",0x1069A78),("Avatar",0x6A25F48),("EntityActor",0x1767A98),("ActorManager",0x5D6A840),("AvatarActor",0x7EF06C0),("BaseActor",0x1767F80),("Entity",0x405A218)]:
    show(nm, off)
