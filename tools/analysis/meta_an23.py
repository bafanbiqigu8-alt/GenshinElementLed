import mmap, struct
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
def fq(v):
    pat=struct.pack('<Q',v); res=[]; st=0
    while True:
        i=mm.find(pat,st)
        if i<0: break
        res.append(i); st=i+1
    return res
for addr in [0x500068a1c48, 0x5000682c468, 0x500068d1365]:
    r=fq(addr)
    print(hex(addr), len(r), [hex(BASE+x) for x in r[:8]])
    for x in r[:3]:
        print("  ctx@%x:"%x, mm[x-0x30:x+0x40].hex(' '))
