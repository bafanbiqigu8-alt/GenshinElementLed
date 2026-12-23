import mmap, struct
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
def find_qword(v):
    pat = struct.pack('<Q', v)
    res=[]; st=0
    while True:
        i = mm.find(pat, st)
        if i<0: break
        res.append(i); st=i+1
    return res
addr = 0x500010640f0
r = find_qword(addr)
print("qword refs to mscorlib.dll str:", len(r), [hex(x) for x in r[:10]])
for off in r[:4]:
    print(hex(off), mm[off-32:off+64].hex(' '))
