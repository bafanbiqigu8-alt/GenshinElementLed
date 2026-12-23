import struct, collections, sys

p = r"D:\GenshinElementLed\tmp\hits3.bin"
d = open(p, "rb").read()
n = struct.unpack_from("<I", d, 0)[0]
hits = []
off = 4
for i in range(n):
    a, vid = struct.unpack_from("<QI", d, off)
    off += 12
    hits.append((a, vid))
print("total hits", n)
cnt = collections.Counter(v for _, v in hits)
print("distinct", len(cnt), "top:", cnt.most_common(15))

# clusters: gap <= 256
clusters = []
cur = [hits[0]]
for h in hits[1:]:
    if h[0] - cur[-1][0] <= 256:
        cur.append(h)
    else:
        clusters.append(cur)
        cur = [h]
clusters.append(cur)
print("clusters", len(clusters))

small = []
for c in clusters:
    ids = sorted(set(v for _, v in c))
    span = c[-1][0] - c[0][0]
    if 2 <= len(ids) <= 10 and len(c) <= 40:
        small.append((c[0][0], c[-1][0], len(c), ids, span))
print("\n=== small clusters (2..10 distinct, <=40 hits) ===")
for s in small:
    print(f"  0x{s[0]:X}..0x{s[1]:X} n={s[2]} span={s[4]} ids={s[3]}")

print("\n=== clusters containing target ids ===")
for target in [10000070, 10000074, 10000071, 10000106, 10000103, 10000030]:
    print(f"--- {target} ---")
    for c in clusters:
        ids = sorted(set(v for _, v in c))
        if target in ids:
            span = c[-1][0] - c[0][0]
            print(f"  0x{c[0][0]:X}..0x{c[-1][0]:X} n={len(c)} distinct={len(ids)} span={span} ids={ids[:16]}{'...' if len(ids)>16 else ''}")

print("\n=== isolated hits for targets (no other known hit within 512 bytes) ===")
for target in [10000070, 10000106, 10000103, 10000030]:
    print(f"--- {target} ---")
    addrs = [a for a, v in hits if v == target]
    for a in addrs:
        # neighbors in hits sorted
        import bisect
        i = bisect.bisect_left(hits, (a, 0))
        lo = hits[i-1][0] if i > 0 else 0
        hi = hits[i+1][0] if i+1 < len(hits) else 0
        if (a - lo if i > 0 else 99999) > 512 and (hi - a if i+1 < len(hits) else 99999) > 512:
            print(f"  0x{a:X}")

# tight windows: 4 distinct known ids within 32 bytes
print("\n=== tight windows (>=4 distinct in 32 bytes) ===")
for i in range(len(hits)):
    base = hits[i][0]
    j = i
    ids = set()
    addrs = []
    while j < len(hits) and hits[j][0] - base <= 32:
        ids.add(hits[j][1]); addrs.append((hits[j][0], hits[j][1]))
        j += 1
    if j - i >= 4 and len(ids) >= 4 and (j - i) <= 12:
        print(f"  0x{base:X}: {addrs}")