import struct
b = open(r"D:\GenshinElementLed\tmp\v19_A.bin",'rb').read()
A = 0x7000716C000
def fq(v):
    pat=struct.pack('<Q',v); res=[]; st=0
    while True:
        i=b.find(pat,st)
        if i<0: break
        res.append(i); st=i+1
    return res
tgts = {"AvatarActor":0x50007EF1670, "EntityActor":0x50001768A48, "ActorManager":0x50005D6B7F0, "String":0x5000106C588, "Avatar":0x50006A26EF8, "AvatarInfo":0x500068B6030}
for nm,v in tgts.items():
    r=fq(v)
    print(nm, hex(v), len(r), [hex(A+x) for x in r[:12]])
