import struct, os
d = r"D:\GenshinElementLed\tmp\probe_ctx"
for name, target in [("manual_9C4DE10.bin",0x9C4DE10),("manual_9417190.bin",0x9417190),("manual_944A1B0.bin",0x944A1B0),("manual_96BD8D0.bin",0x96BD8D0),("manual_966C4B0.bin",0x966C4B0),("manual_9090510.bin",0x9090510)]:
    p = os.path.join(d, name)
    if not os.path.exists(p): print("missing", name); continue
    b = open(p,'rb').read()
    base = (target - 2048) & ~0xF
    off = target - base
    print("==", name)
    for i in range(0, 10):
        o = off + i*8
        v = struct.unpack_from('<Q', b, o)[0]
        print(f"  +0x{i*8:02X}: 0x{v:016X}")
