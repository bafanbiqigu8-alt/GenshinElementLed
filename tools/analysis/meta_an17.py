import mmap, struct
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
def find_u32(v, limit=20):
    pat = struct.pack('<I', v)
    res=[]; st=0
    while True:
        i = mm.find(pat, st)
        if i<0: break
        res.append(i); st=i+1
        if len(res)>=limit: break
    return res
# mscorlib.dll string offset relative to region base
for nm, off in [("mscorlib.dll", 0x10630F0), ("Assembly-CSharp.dll", 0x1063F90+0x1000-0x1000), ]:
    pass
i = mm.find(b"mscorlib.dll")
print("mscorlib.dll at dump off", hex(i), "rel base", hex(i))
for v in [i, 0x50000001000+i]:
    r = find_u32(v, 10)
    print("u32 %x ->"%v, [hex(x) for x in r])
