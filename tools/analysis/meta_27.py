import struct
DATA = open(r"D:\GenshinElementLed\tmp\meta_50000001000.bin",'rb').read()
BASE=0x50000001000
def dump(addr, back=0x10, fwd=0x80):
    off = addr-BASE
    b = DATA[off-back:off+fwd]
    for i in range(0, len(b), 0x10):
        row=b[i:i+0x10]
        q=struct.unpack('<QQ',row)
        s="".join(chr(c) if 32<=c<127 else '.' for c in row)
        print("%+03x: %016x %016x  %s" % (i-back, q[0], q[1], s))
for addr in [0x5000106c588]:
    print("== ", hex(addr))
    dump(addr)
