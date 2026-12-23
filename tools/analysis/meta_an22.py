import mmap, struct, re
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000
def peek(addr, n=0x80):
    off = addr - BASE
    b = mm[off:off+n]
    print("peek", hex(addr), "off", hex(off))
    for i in range(0,n,0x10):
        row=b[i:i+0x10]
        q=struct.unpack('<QQ',row)
        s="".join(chr(c) if 32<=c<127 else '.' for c in row)
        print("  %04x: %016x %016x %s" % (i,q[0],q[1],s))
peek(0x50000001000 + 0x13f3a08, 0x60)
peek(0x50008a50ef0, 0x60)
peek(0x50005d6bf70, 0x60)   # 0x5d6b7f0 offset (byval arg) => abs? wait 0x5d6b7f0 is offset relative BASE
print("type at BASE+0x5d6b7f0:")
peek(0x50000001000 + 0x5d6b7f0, 0x60)
