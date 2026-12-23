import mmap, struct
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000
MOD_BASE = 0x7FF6B50F0000
def rec(addr, n=0x200):
    off = addr - BASE
    b = mm[off:off+n]
    print("=== record", hex(addr))
    for i in range(0, n, 0x10):
        row = b[i:i+0x10]
        q = struct.unpack('<QQ', row)
        s = "".join(chr(c) if 32<=c<127 else '.' for c in row)
        print("%04x: %016x %016x  %s" % (i, q[0], q[1], s))
rec(0x50005d6b840, 0x120)
