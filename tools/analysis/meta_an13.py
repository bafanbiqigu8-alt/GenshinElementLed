import mmap, struct, numpy as np, json
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
Q = np.frombuffer(mm, dtype=np.uint64)
hits = json.load(open(r"D:\GenshinElementLed\tmp\klass_hits.json"))
byoff = {h[0]: h[2] for h in hits}
def find_refs(addr):
    tgt = np.uint64(addr)
    idx = np.nonzero(Q == tgt)[0]
    return [int(i*8) for i in idx]
names = ["EntityActor","Avatar","AvatarActor","ActorManager","ActorManagerData","BaseActor","Entity","Team","AvatarInfo","Player"]
for nm in names:
    for h in [x for x in hits if x[2]==nm][:3]:
        absa = BASE + h[0]
        refs = find_refs(absa)
        print("%s @0x%X refs_in_meta=%d -> %s" % (nm, absa, len(refs), [hex(BASE+r) for r in refs[:6]]))
