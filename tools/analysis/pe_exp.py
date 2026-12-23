import struct
p = r"C:\Program Files\miHoYo\hk4e_cn\YuanShen.exe"
b = open(p,'rb').read(0x8000000)
e_lfanew = struct.unpack_from('<I', b, 0x3C)[0]
assert b[e_lfanew:e_lfanew+4] == b'PE\0\0'
coff = e_lfanew + 4
machine, nsec, ts, psym, nsym, optsize, chars = struct.unpack_from('<HHIIIHH', b, coff)
print("machine", hex(machine), "nsec", nsec, "optsize", optsize)
opt = coff + 20
magic = struct.unpack_from('<H', b, opt)[0]
dd = opt + (112 if magic == 0x20b else 96)
exp_rva, exp_size = struct.unpack_from('<II', b, dd)
print("export dir rva", hex(exp_rva), "size", exp_size)
sect = opt + optsize
secs = []
for i in range(nsec):
    name = b[sect+i*40:sect+i*40+8].rstrip(b'\0')
    vsize, vaddr, rsize, rptr = struct.unpack_from('<IIII', b, sect+i*40+8)
    secs.append((name, vaddr, vsize, rptr, rsize))
    # print(name, hex(vaddr), hex(vsize), hex(rptr), hex(rsize))
def rva2off(r):
    for name, va, vs, rp, rs in secs:
        if va <= r < va + max(vs, rs):
            return rp + (r - va)
    return None
off = rva2off(exp_rva)
print("export dir off", hex(off) if off else None)
vals = struct.unpack_from('<IIIIIIIIIII', b, off)
ch, ts2, maj, minr, nameRva, base, nfunc, nnames, afunc, anames, aords = vals
print("nfunc", nfunc, "nnames", nnames, "afunc", hex(afunc), "anames", hex(anames), "aords", hex(aords))
noff = rva2off(anames)
names = []
for i in range(min(nnames, 5000)):
    nrva = struct.unpack_from('<I', b, noff + i*4)[0]
    no = rva2off(nrva)
    if no is None: break
    s = b[no:b.index(b'\0', no)].decode('latin1', 'replace')
    names.append(s)
print("names read", len(names))
print("sample:", names[:30])
print("il2cpp:", [n for n in names if 'il2cpp' in n.lower()][:30])
