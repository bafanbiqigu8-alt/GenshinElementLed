import json, struct
DATA = open(r"D:\GenshinElementLed\tmp\meta_50000001000.bin",'rb').read()
BASE=0x50000001000
hits = json.load(open(r"D:\GenshinElementLed\tmp\klass_hits.json"))
def q(addr): return struct.unpack_from('<Q',DATA,addr-BASE)[0]
def s_at(addr):
    off=addr-BASE; out=[]
    for c in DATA[off:off+40]:
        if c==0: break
        if not(32<=c<127): return None
        out.append(chr(c))
    return ''.join(out)
want = ["EntityActor","AvatarActor","ActorManager","ActorManagerData","Team","SelfTeam","Avatar","AvatarInfo","AvatarState","AvatarStateData","Player","BaseActor","Entity"]
found={}
for off,nptr,name in hits:
    if name in want and name not in found:
        kl = BASE+off-0x50
        nm = s_at(q(kl+0x70)) if 0x50000001000<=q(kl+0x70)<BASE+len(DATA) else None
        if nm==name:
            found[name]=kl
for k,v in found.items(): print("%-20s 0x%X"%(k,v))
print("missing:", [w for w in want if w not in found])
