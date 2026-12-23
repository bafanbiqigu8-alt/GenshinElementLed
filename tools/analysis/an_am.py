import sys, mmap, struct
sys.path.insert(0, r"D:\GenshinElementLed\tmp")
from an_lib import *
mmf = open(r"D:\GenshinElementLed\tmp\meta_50000001000.bin",'rb')
mm = mmap.mmap(mmf.fileno(),0,access=mmap.ACCESS_READ)
am = 0x50005d6b840
b = mm[am-BASE:am-BASE+0x140]
ptrs = struct.unpack('<%dQ' % ((len(b)-0x80)//8), b[0x80:])
for i,pt in enumerate(ptrs):
    print("=== #%d %x rva %x" % (i, pt, pt-MOD_BASE))
    print(dis(pt, 0x90))
