import mmap, re
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
for pat in [b"avatarId", b"AvatarId", b"get_avatarId", b"GetAvatarId", b"get_avatar", b"localAvatar", b"LocalAvatar"]:
    offs=[]; st=0
    while True:
        i = mm.find(pat, st)
        if i<0: break
        offs.append(i); st=i+1
    print(pat, len(offs), [(hex(BASE+o), mm[max(0,o-24):o+56]) for o in offs[:4]])
