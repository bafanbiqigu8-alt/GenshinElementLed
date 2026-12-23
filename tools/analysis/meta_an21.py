import mmap, struct, json
from capstone import *
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000
EXE = r"C:\Program Files\miHoYo\hk4e_cn\YuanShen.exe"
ef = open(EXE,'rb'); elen = 0
import os
elen = os.path.getsize(EXE); em = mmap.mmap(ef.fileno(),0,access=mmap.ACCESS_READ)
pe = struct.unpack('<I', em[0x3c:0x40])[0]
nsec = struct.unpack('<H', em[pe+6:pe+8])[0]
opt = pe+24; optsz = struct.unpack('<H', em[pe+20:pe+22])[0]
sec0 = opt + optsz
secs=[]
for i in range(nsec):
    off = sec0 + i*40
    name = em[off:off+8].rstrip(b'\0').decode(errors='replace')
    vs, va, rs, ro = struct.unpack('<IIII', em[off+8:off+24])
    secs.append((name, va, vs, ro, rs))
    print(name, hex(va), hex(vs), hex(ro), hex(rs))
def rva2raw(rva):
    for name, va, vs, ro, rs in secs:
        if va <= rva < va+max(vs,rs):
            return ro + (rva-va)
    return None
MOD_BASE = 0x7FF6B50F0000
addr = 0x50005d6b840
off = addr - BASE
b = mm[off:off+0x140]
ptrs = struct.unpack('<%dQ' % ((len(b)-0x80)//8), b[0x80:])
md = Cs(CS_ARCH_X86, CS_MODE_64)
print("ActorManager methods:", len(ptrs))
for i,pt in enumerate(ptrs):
    rva = pt - MOD_BASE
    raw = rva2raw(rva)
    print("--- #%d ptr=%x rva=%x raw=%s" % (i, pt, rva, hex(raw) if raw else None))
    if raw and raw < elen:
        code = em[raw:raw+0x60]
        for ins in md.disasm(code, pt):
            print("    %x: %-8s %s" % (ins.address, ins.mnemonic, ins.op_str))
            if ins.mnemonic in ('ret','int3'): break
