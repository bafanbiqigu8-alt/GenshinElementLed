import mmap, struct
p = r"D:\GenshinElementLed\tmp\meta_50000001000.bin"
f = open(p,'rb'); mm = mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
BASE = 0x50000001000; n=len(mm)
for s in [b"Assembly-CSharp.dll", b"Assembly-CSharp\0", b"UnityEngine.CoreModule.dll", b"mscorlib.dll", b"MoleMole"]:
    offs=[]; st=0
    while True:
        i = mm.find(s, st)
        if i<0: break
        offs.append(i); st=i+1
    print(s, len(offs), [hex(BASE+o) for o in offs[:8]])
    if offs:
        o = offs[0]
        print("   ctx:", mm[max(0,o-40):o+80])
