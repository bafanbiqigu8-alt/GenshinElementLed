import struct
DATA = open(r"D:\GenshinElementLed\tmp\meta_50000001000.bin",'rb').read()
BASE=0x50000001000
n=len(DATA)
def find_q(v):
    pat=struct.pack('<Q',v); res=[]; st=0
    while True:
        i=DATA.find(pat,st)
        if i<0: break
        res.append(i); st=i+1
    return res
def str_at(addr, mx=64):
    off=addr-BASE
    if off<0 or off>=n: return None
    b=DATA[off:off+mx]; out=[]
    for c in b:
        if c==0: break
        if not (32<=c<127): return None
        out.append(chr(c))
    if len(out)<2: return None
    return ''.join(out)
# EntityActor name ptr
nameptr = 0x50001768F20
res = find_q(nameptr)
print("qword refs to EntityActor name:", len(res), [hex(BASE+x) for x in res[:20]])
for x in res[:20]:
    cand = BASE + x - 0x70
    # print candidate record if candidate+0x70 == nameptr
    print("cand", hex(cand), "check", hex(struct.unpack_from('<Q',DATA,x)[0]))
