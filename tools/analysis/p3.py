import struct, os
d = r"D:\GenshinElementLed\tmp\probe_ctx"
for target in [0x67713108,0x23D3824D8,0x23F067F98,0x23D382580,0x23E9ED310]:
    name = "manual_%X.bin" % target
    p = os.path.join(d, name)
    if not os.path.exists(p): print("missing", name); continue
    b = open(p,'rb').read()
    base = (target - 2048) & ~0xF
    off = target - base
    print("==", name, "base", hex(base))
    for i in range(0, 24):
        o = off + i*8
        if o+8 > len(b): break
        v = struct.unpack_from('<Q', b, o)[0]
        s = ""
        b8 = b[o:o+8]
        print(f"  +0x{i*8:03X}: 0x{v:016X}")
