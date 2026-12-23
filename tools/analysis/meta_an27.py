import mmap, struct
mm=mmap.mmap(open(r"D:\GenshinElementLed\tmp\meta_50000001000.bin",'rb').fileno(),0,access=mmap.ACCESS_READ)
BASE=0x50000001000
for addr in [0x5000106c588]:
    off = addr-BASE
    b = mm[off-0x10:off+0x80]
    for i in range(0, len(b), 0x10):
        row=b[i:i+0x10]
        q=struct.unpack('<QQ',row)
        s="".join(chr(c) if 32<=c<127 else '.' for c in row)
        print("%03x: %016x %016x  %s" % (i-0x10, q[0], q[1], s))
