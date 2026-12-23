import mmap, struct, numpy as np, json, bisect
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
Q = np.frombuffer(mm, dtype=np.uint64)
hits = json.load(open(r"D:\GenshinElementLed\tmp\klass_hits.json"))
byoff = {h[0]: h[2] for h in hits}
def name_at_abs(absaddr):
    o = absaddr - BASE
    if o < 0 or o+1 >= n: return None
    e = mm.find(b'\0', o, min(o+80,n))
    if e < 0 or e-o < 2: return None
    s = mm[o:e]
    try: t = s.decode('ascii')
    except: return None
    return t if all(32<=c<127 for c in s) else None
def inspect(addr, label):
    o = addr - BASE
    print("--- %s 0x%X (off 0x%X) ---" % (label, addr, o))
    for k in range(0, 0x60, 16):
        a=int(Q[o//8+k//8]); b=int(Q[o//8+k//8+1])
        s1 = name_at_abs(a) if BASE <= a < BASE+n else None
        s2 = name_at_abs(b) if BASE <= b < BASE+n else None
        print("  +0x%02X: %016X %016X %s %s" % (k, a, b, ('"%s"'%s1) if s1 else '', ('"%s"'%s2) if s2 else ''))
inspect(0x5000C2A8230, "EntityActor +0x18 target")
inspect(0x5000C2ACC18, "BaseActor +0x18 target")
# check if these offsets are in hits
for v in [0x5000C2A8230, 0x5000C2ACC18]:
    oo = v - BASE
    print(hex(v), "hit name:", byoff.get(oo))
    i = bisect.bisect_right(sorted(byoff), oo)
    print("   nearest hits before/after:", hex(sorted(byoff)[i-1]), byoff[sorted(byoff)[i-1]], "|", hex(sorted(byoff)[i]), byoff[sorted(byoff)[i]])
