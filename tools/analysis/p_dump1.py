import struct, os
d = r"D:\GenshinElementLed\tmp\probe_ctx"
def load(addr):
    base = (addr - 2048) & ~0xF
    p = os.path.join(d, "manual_%X.bin" % addr)
    if not os.path.exists(p):
        p = os.path.join(d, "inproc_%X.bin" % addr)
    if not os.path.exists(p):
        print("missing", hex(addr)); return None, 0
    b = open(p,'rb').read()
    return b, base
for addr in [0x50001768A98, 0x50001768F20]:
    b, base = load(addr)
    if b is None: continue
    print(hex(addr), "file", len(b), "base", hex(base), "off", hex(addr-base))
    off = addr - base
    chunk = b[off:off+0x100]
    for i in range(0, 0x100, 16):
        row = chunk[i:i+16]
        if not any(row): continue
        q1 = struct.unpack_from('<Q', row, 0)[0]
        q2 = struct.unpack_from('<Q', row, 8)[0]
        asc = ''.join(chr(c) if 32<=c<127 else '.' for c in row)
        print("  +%03x: %016x %016x  %s" % (i, q1, q2, asc))
