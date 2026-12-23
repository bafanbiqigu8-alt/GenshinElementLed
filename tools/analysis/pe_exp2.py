import struct
p = r"C:\Program Files\miHoYo\hk4e_cn\YuanShen.exe"
b = open(p,'rb').read(0x4000000)
base_off = 0x3b1b3b8
ch, ts, maj, minr, nameRva, base, nfunc, nnames, afunc, anames, aords = struct.unpack_from('<IIIIIIIIIII', b, base_off)
delta = 0xE00  # rdata rva 0x2087000 -> raw 0x2086200
def r2o(r): return r - delta
for i in range(nnames):
    nrva = struct.unpack_from('<I', b, r2o(anames) + i*4)[0]
    no = r2o(nrva)
    print(b[no:b.index(b'\0', no)])
print("ordinals/funcs:")
for i in range(nnames):
    ordv = struct.unpack_from('<H', b, r2o(aords) + i*2)[0]
    frva = struct.unpack_from('<I', b, r2o(afunc) + ordv*4)[0]
    print(i, ordv, hex(frva))
