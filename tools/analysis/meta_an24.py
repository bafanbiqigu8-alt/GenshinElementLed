import mmap, struct, json
p=r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f=open(p,'rb'); mm=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
hits=json.load(open(r"D:\GenshinElementLed\tmp\klass_hits.json"))
BASE=0x50000001000
from collections import Counter
c18=[]; c48=0; c38=Counter(); c00=Counter()
for off,nptr,name in hits:
    b=mm[off:off+0x80]
    q=struct.unpack('<16Q',b)
    if q[3]: c18.append((name,hex(BASE+off),hex(q[3])))
    if q[9]: c48+=1
    c00[q[0]]+=1
print("records",len(hits))
print("+0x18 nonzero:",len(c18))
for x in c18[:40]: print("  ",x)
print("+0x48 nonzero count:",c48)
print("q0 top:",c00.most_common(6))
