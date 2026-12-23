import struct, re
DATA = open(r"D:\GenshinElementLed\tmp\meta_50000001000.bin",'rb').read()
BASE=0x50000001000
def str_at(addr, n=64):
    off=addr-BASE
    b=DATA[off:off+n]
    out=[]
    for c in b:
        if c==0: break
        out.append(chr(c) if 32<=c<127 else '?')
    return ''.join(out)
for addr in [0x500010750e0, 0x50001075868, 0x500010787e8, 0x50001078768, 0x500010664d8, 0x50001061338]:
    print(hex(addr), "->", repr(str_at(addr)))
