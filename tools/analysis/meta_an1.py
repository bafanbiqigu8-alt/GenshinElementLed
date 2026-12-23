import struct, mmap
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000
n = len(mm)
print("size", hex(n), n)
i = mm.find(b'\xaf\x1b\xb1\xfa')
print("sanity 0xFAB11BAF hits:", hex(i) if i>=0 else None)
if i>=0:
    print("at addr", hex(BASE+i)); print(mm[i:i+64].hex())
addr = 0x50001768A98
off = addr - BASE
print("EntityActor klass off", hex(off)); print(mm[off:off+0x40].hex())
j = mm.find(b"EntityActor\0")
print("EntityActor str off", hex(j), "addr", hex(BASE+j))
print("first 16 qwords:")
for k in range(16):
    print("  +%03x: %016x" % (k*8, struct.unpack_from('<Q', mm, k*8)[0]))
# does region contain many 0x5000 pointers at start (pointer table)?
import collections
cnt=0; tot=0
for k in range(0, 0x100000, 8):
    v=struct.unpack_from('<Q', mm, k)[0]; tot+=1
    if 0x50000000000 <= v < 0x50000000000+n+0x1000: cnt+=1
print("first 1MB: pointers into region = %d / %d" % (cnt, tot))
