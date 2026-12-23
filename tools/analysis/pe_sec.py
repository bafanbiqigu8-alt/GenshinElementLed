import struct
p = r"C:\Program Files\miHoYo\hk4e_cn\YuanShen.exe"
f = open(p,'rb'); b = f.read(0x8000000)
e_lfanew = struct.unpack_from('<I', b, 0x3C)[0]
coff = e_lfanew + 4
machine, nsec, ts, psym, nsym, optsize, chars = struct.unpack_from('<HHIIIHH', b, coff)
opt = coff + 20; sect = opt + optsize
for i in range(nsec):
    name = b[sect+i*40:sect+i*40+8].rstrip(b'\0')
    vsize, vaddr, rsize, rptr = struct.unpack_from('<IIII', b, sect+i*40+8)
    print(name, "va", hex(vaddr), "vs", hex(vsize), "raw", hex(rptr), "rs", hex(rsize))
# check bytes at file offset 0x3b1b3b8
print(b[0x3b1b3b8:0x3b1b3b8+64].hex())
print(b[0x3b1c1b8:0x3b1c1b8+64].hex())
