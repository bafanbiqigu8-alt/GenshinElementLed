import struct, mmap
BASE = 0x7000716C000
b = open(r"D:\GenshinElementLed\tmp\v19_A.bin",'rb').read()
print("len", hex(len(b)))
# sample qwords
import collections
cnt = collections.Counter()
for i in range(0, min(len(b), 0x3000), 8):
    v = struct.unpack_from('<Q', b, i)[0]
    if v==0: c='0'
    elif 0x50000000000 <= v < 0x50010000000: c='meta'
    elif 0x7FF6B000000 <= v < 0x7FF7C000000: c='mod'
    elif 0x70000000000 <= v < 0x80000000000: c='heap70'
    elif v < 0x10000: c='small'
    else: c='other'
    cnt[c]+=1
print(cnt)
for i in range(0, 0x200, 8):
    v = struct.unpack_from('<Q', b, i)[0]
    print("%04x: %016x" % (i, v))
