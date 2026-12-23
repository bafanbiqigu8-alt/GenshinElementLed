import mmap, struct, os
from capstone import *
BASE = 0x50000001000
EXE = r"C:\Program Files\miHoYo\hk4e_cn\YuanShen.exe"
MOD_BASE = 0x7FF6B50F0000

class PE:
    def __init__(self, path):
        self.f = open(path,'rb'); self.size = os.path.getsize(path)
        self.m = mmap.mmap(self.f.fileno(),0,access=mmap.ACCESS_READ)
        pe = struct.unpack('<I', self.m[0x3c:0x40])[0]
        nsec = struct.unpack('<H', self.m[pe+6:pe+8])[0]
        opt = pe+24; optsz = struct.unpack('<H', self.m[pe+20:pe+22])[0]
        sec0 = opt + optsz
        self.secs=[]
        for i in range(nsec):
            off = sec0 + i*40
            name = self.m[off:off+8].rstrip(b'\0').decode(errors='replace')
            vs, va, rs, ro = struct.unpack('<IIII', self.m[off+8:off+24])
            self.secs.append((name, va, vs, ro, rs))
        for n,va,vs,ro,rs in self.secs:
            if n=='.pdata':
                self.pdata_raw = ro; self.pdata_va = va; self.pdata_n = rs//12
    def rva2raw(self, rva):
        for n,va,vs,ro,rs in self.secs:
            if va <= rva < va+max(vs,rs):
                return ro + (rva-va)
        return None
    def read(self, rva, n):
        raw = self.rva2raw(rva)
        return self.m[raw:raw+n] if raw is not None else None
    def func_by_rva(self, rva):
        lo, hi = 0, self.pdata_n-1
        while lo <= hi:
            mid = (lo+hi)//2
            p = self.pdata_raw + mid*12
            b,e,u = struct.unpack('<III', self.m[p:p+12])
            if b <= rva < e: return (b,e)
            if rva < b: hi = mid-1
            else: lo = mid+1
        return None

pe = PE(EXE)
md = Cs(CS_ARCH_X86, CS_MODE_64)

def dis(addr, maxbytes=0x120):
    rva = addr - MOD_BASE
    fr = pe.func_by_rva(rva)
    end = fr[1] if fr else rva+maxbytes
    n = min(end-rva, maxbytes)
    code = pe.read(rva, n)
    out=[]
    for ins in md.disasm(code, addr):
        out.append("  %x: %-10s %s" % (ins.address, ins.mnemonic, ins.op_str))
        if ins.mnemonic == 'int3': break
    return "\n".join(out)
