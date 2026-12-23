import struct
b = open(r"D:\GenshinElementLed\tmp\v19_A.bin",'rb').read()
n = len(b)
step = 0x10000
for i in range(0, n, step):
    seg = b[i:i+step]
    nz = sum(1 for x in seg if x)
    if nz > 16:
        print("blk +0x%06x nz=%d first=%s" % (i, nz, seg[:48].hex()))
