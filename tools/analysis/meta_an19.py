import json
hits = json.load(open(r"D:\GenshinElementLed\tmp\klass_hits.json"))
BASE = 0x50000001000
kws = ["avatar", "team", "actormanager", "playermanager", "singleton", "leader", "localplayer", "maincamera"]
out = []
for off, nptr, name in hits:
    ln = name.lower()
    if any(k in ln for k in kws):
        out.append((off, name))
print(len(out))
seen = {}
for off, name in out:
    if name not in seen:
        seen[name] = off
names = sorted(seen.items(), key=lambda x: x[1])
for name, off in names:
    print("%-46s %x" % (name, BASE+off))
