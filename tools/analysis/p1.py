import struct, os
d = r"D:\GenshinElementLed\tmp\probe_ctx"
def show(name, target, nq=20):
    p = os.path.join(d, name)
    b = open(p,'rb').read()
    base = (target - 2048) & ~0xF
    off = target - base
    print("==", name, len(b), "target", hex(target), "base", hex(base), "off", hex(off))
    for i in range(0, nq):
        o = off + i*8
        if o+8 <= len(b):
            v = struct.unpack_from('<Q', b, o)[0]
            print(f"  +0x{i*8:03X} @0x{base+o:X}: 0x{v:016X}")
show("manual_50001768A98.bin", 0x50001768A98, 24)
show("manual_6E59E0F8.bin", 0x6E59E0F8, 12)
