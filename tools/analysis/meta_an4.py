import mmap
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
for s in [b"TeamManager", b"EntityManager", b"AvatarManager", b"LocalAvatar", b"VCBaseCombat", b"BaseEntity", b"AvatarData", b"EntityActor", b"EntityAvatar"]:
    offs=[]; st=0
    while True:
        i = mm.find(s, st)
        if i<0: break
        offs.append(i); st=i+1
    print(s.decode(), len(offs), [hex(BASE+o) for o in offs[:10]])
