import sys, mmap, struct, re
sys.path.insert(0, r"D:\GenshinElementLed\tmp")
from an_lib import *
mmf = open(r"D:\GenshinElementLed\tmp\meta_50000001000.bin",'rb')
mm = mmap.mmap(mmf.fileno(),0,access=mmap.ACCESS_READ)
am = 0x50005d6b840
b = mm[am-BASE:am-BASE+0x140]
ptrs = struct.unpack('<%dQ' % ((len(b)-0x80)//8), b[0x80:])
for i,pt in enumerate(ptrs):
    rva = pt-MOD_BASE
    code = pe.read(rva, 0x300)
    targets=[]
    prev=None
    for ins in md.disasm(code, pt):
        m = re.search(r'\[rip ([+-]) (0x[0-9a-f]+)\]', ins.op_str)
        if m:
            disp = int(m.group(2),16) * (1 if m.group(1)=='+' else -1)
            tgt = ins.address + ins.size + disp
            targets.append((tgt-MOD_BASE, ins.mnemonic))
        if ins.mnemonic=='int3': break
    print("#%d rva %x refs:" % (i, rva), ["%s @rva %x"%(t[1], t[0]) for t in targets][:14])

