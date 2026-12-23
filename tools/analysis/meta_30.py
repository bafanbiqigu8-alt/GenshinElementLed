import struct
DATA = open(r"D:\GenshinElementLed\tmp\meta_50000001000.bin",'rb').read()
BASE=0x50000001000
def q(addr): return struct.unpack_from('<Q',DATA,addr-BASE)[0]
def dump(addr, ln=0x130):
    print("=== class @", hex(addr))
    for i in range(0, ln, 8):
        v=q(addr+i)
        extra=""
        if 0x50000001000<=v<0x50010000000+0x1000:
            off=v-BASE
            b=DATA[off:off+40]
            s="".join(chr(c) if 32<=c<127 else '.' for c in b)
            if sum(1 for c in b[:8] if 32<=c<127)>=4: extra="  '"+s+"'"
        print("  +%03x: %016x%s" % (i, v, extra))
for nm, rec in [("EntityActor",0x50001768A98), ("ActorManager",0x50005d6b840), ("AvatarActor",0x50007EF16C0)]:
    klass = rec - 0x50
    print(nm, "klass cand", hex(klass), "nameptr@+0x70 check:", hex(q(klass+0x70)))
    dump(klass, 0x100)
    print()
