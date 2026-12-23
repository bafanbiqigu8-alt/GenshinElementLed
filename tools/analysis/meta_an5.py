import mmap, struct, numpy as np
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
def ctx(addr, back=32, fwd=48):
    o = addr-BASE
    print(hex(addr), repr(mm[o-back:o+fwd]))
for a in [0x50006e65d30, 0x500045fb52f, 0x50009109e90, 0x500013dfafe, 0x500071bde28, 0x5000648c5c8]:
    ctx(a)
# refs to TeamManager string
tgt = struct.pack('<Q', 0x50006e65d30)
pos = 0
while True:
    i = mm.find(tgt, pos)
    if i<0: break
    print("ref to TeamManager str at off 0x%X (addr 0x%X)" % (i, BASE+i))
    pos = i+1
