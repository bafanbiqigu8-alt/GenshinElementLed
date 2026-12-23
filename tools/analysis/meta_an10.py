import mmap, struct, numpy as np, json
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
Q = np.frombuffer(mm, dtype=np.uint64)
hits = json.load(open(r"D:\GenshinElementLed\tmp\klass_hits.json"))
hits.sort(key=lambda x: x[0])
# find Void record
for i,h in enumerate(hits):
    if h[2]=="Void" and h[0]==0x1069F08:
        nm, no, gap = hits[i+1][2], hits[i+1][0], hits[i+1][0]-h[0]
        print("Void at 0x%X next=%s 0x%X gap=0x%X" % (h[0], nm, no, gap))
        break
def dump(off, ln):
    for k in range(0, ln, 16):
        a = int(Q[(off+k)//8]); b = int(Q[(off+k)//8+1])
        print("  +0x%03X: %016X %016X" % (k, a, b))
print("=== Void 0x1069F08 len 0xF0+0x10 ===")
dump(0x1069F08, 0x100)
print("=== next record name?", hits[[i for i,h in enumerate(hits) if h[2]=="Void" and h[0]==0x1069F08][0]+1][:3])
