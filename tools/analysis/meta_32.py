import json
hits = json.load(open(r"D:\GenshinElementLed\tmp\klass_hits.json"))
BASE=0x50000001000
seen={}
for off,nptr,name in hits:
    if name not in seen and name.isascii() and len(name)>=4 and all(c.isalnum() or c in "_`<>$." for c in name):
        seen[name]=BASE+off-0x50
import re
for k in ["Manager", "AvatarActor", "AvatarInfo", "AvatarState", "Team", "Player", "ConfigAvatar"]:
    print("=== kw", k)
    for name,kl in sorted(seen.items(), key=lambda x:x[1]):
        if k.lower() in name.lower() and len(name)<40:
            print("  %-40s %x" % (name, kl))
