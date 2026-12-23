import json, re
hits = json.load(open(r"D:\GenshinElementLed\tmp\klass_hits.json"))
names = sorted(set(h[2] for h in hits))
def show(pat, limit=40):
    r = [n for n in names if re.search(pat, n)]
    print("== /%s/: %d" % (pat, len(r)))
    for n in r[:limit]:
        offs = [hex(h[0]) for h in hits if h[2]==n][:4]
        print("   %s  @%s" % (n, offs))
show(r'^Avatar')
show(r'ActorManager|EntityMgr|EntityManager|TeamMgr|TeamManager|AvatarManager|PendingMgr|Singleton')
show(r'LocalAvatar|MainAvatar|TeamAvatar|LocalPlayer|MainPlayer')
show(r'^(Team|TeamData|LevelTeam|MpTeam)')
show(r'^Entity.*(Manager|Mgr)|^EntitySystem|^EntityActor')
