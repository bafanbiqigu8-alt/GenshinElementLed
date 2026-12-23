import mmap
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000
def dumpstr(off, ln=0x300):
    b = mm[off:off+ln]
    import re
    for m in re.finditer(rb'[ -~]{3,}', b):
        print("  +0x%X: %s" % (m.start(), m.group().decode()))
print("EntityActor rec 0x1767A98 strings:")
dumpstr(0x1767A98+0x480, 0x300)
print("Boolean rec 0x106A0E8 strings near:")
dumpstr(0x106A0E8, 0x190)
