import struct, os
d = r"D:\GenshinElementLed\tmp\probe_ctx"
for name, target in [("manual_6E59E0F8.bin",0x6E59E0F8),("manual_50001768A98.bin",0x50001768A98)]:
    p = os.path.join(d, name); b = open(p,'rb').read()
    base = (target - 2048) & ~0xF; off = target - base
    print("==", name)
    for i in range(0, 40):
        o = off + i*8
        v = struct.unpack_from('<Q', b, o)[0]
        print(f"  +0x{i*8:03X}: 0x{v:016X}")
