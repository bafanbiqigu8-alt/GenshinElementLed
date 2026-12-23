import mmap, struct, sys

META_BASE = 0x50000001000
_f = open(r'D:\GenshinElementLed\tmp\meta_50000001000.bin', 'rb')
META = mmap.mmap(_f.fileno(), 0, access=mmap.ACCESS_READ)

def rd(addr, n):
    """read n bytes at meta addr (0x5000xxxxxxx)"""
    if addr < META_BASE or addr >= META_BASE + len(META):
        return None
    o = addr - META_BASE
    return META[o:o+n]

def u64(addr):
    b = rd(addr, 8)
    return None if b is None else struct.unpack('<Q', b)[0]

def u32(addr):
    b = rd(addr, 4)
    return None if b is None else struct.unpack('<I', b)[0]

def cstr(addr, maxlen=80):
    b = rd(addr, maxlen)
    if b is None: return None
    z = b.find(b'\x00')
    if z >= 0: b = b[:z]
    try: return b.decode('utf-8', 'replace')
    except: return None

def kname(klass):
    p = u64(klass + 0x70)
    if not p: return None
    return cstr(p)

if __name__ == '__main__':
    for a in sys.argv[1:]:
        ka = int(a, 16)
        print(hex(ka), 'name=', kname(ka), 'parent=', u64(ka+0xb0) & 0xffffffff if u64(ka+0xb0) else None)