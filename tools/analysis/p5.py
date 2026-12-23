import struct, os
d = r"D:\GenshinElementLed\tmp\probe_ctx"
for target in [0x144DAFCA8]:
    p = os.path.join(d, "inproc_%X.bin" % target)
    print("exists", os.path.exists(p))
    b = open(p,'rb').read()
    start = (target - 0x800) & ~0xF
    off = target - start
    print("start",hex(start),"off",hex(off),"len",len(b))
    s = (off - 0x100) & ~0xF
    for rel in range(0, 0x180, 16):
        o = s + rel
        if o+16 > len(b): break
        q1, q2 = struct.unpack_from('<QQ', b, o)
        asc = ''.join(chr(c) if 32 <= c < 127 else '.' for c in b[o:o+16])
        mark = " <-- HP" if start+o <= target < start+o+16 else ""
        print(f"0x{start+o:X} ({start+o-target:+#x}): {q1:016X} {q2:016X}  {asc}{mark}")
