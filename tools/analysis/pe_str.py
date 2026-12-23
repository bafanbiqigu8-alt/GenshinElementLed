import mmap, struct
p = r"C:\Program Files\miHoYo\hk4e_cn\YuanShen.exe"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
base = 0x7FF6B50F0000
for s in [b"EntityActor\0", b"VCBaseCombat\0", b"TeamManager\0", b"LocalAvatar\0"]:
    offs=[]; start=0
    while True:
        i = mm.find(s, start)
        if i < 0: break
        offs.append(i); start = i+1
    print(s, len(offs), [hex(o) for o in offs[:8]])
# check rva of 0x7FF6B8B35B90 -> rva
print("rva of 0x7FF6B8B35B90 =", hex(0x7FF6B8B35B90 - base))
# dump around that rva on disk: rdata rva 0x2087000 -> raw 0x2086200
rva = 0x7FF6B8B35B90 - base
raw = rva - 0xE00
print(mm[raw-32:raw+64])
# also check .il2cpp section start bytes
print("il2cpp head:", mm[0x6336a00:0x6336a00+64].hex())
