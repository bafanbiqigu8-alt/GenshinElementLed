#!/usr/bin/env python3
"""从 data/characters.json（+ data/trial_avatars.json）生成 Rust 静态表 `HutaoPlugin/native/src/avatar_table.rs`。

表项：(avatarId, 名字, 元素索引)
  - 元素索引 0..6 对应 templates::ELEMENT_KEYS: pyro hydro anemo electro dendro cryo geo
  - 9 = ELEM_TRAVELER（旅行者：10000005 空 / 10000007 荧，元素由 ini 的 traveler_element 决定）
  - 100009xx 段是剧情/活动试玩角色（AvatarExcelConfigData 里的本体复制行，id 不同）：
    按 sideIconName 与本体头像 icon 匹配，继承本体的名字和元素，名字加「·试用」后缀。

用法： python tools/gen_avatar_table.py
"""
import json
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "data", "characters.json")
TRIAL_SRC = os.path.join(ROOT, "data", "trial_avatars.json")
DST = os.path.join(ROOT, "HutaoPlugin", "native", "src", "avatar_table.rs")

ELEM_KEYS = ["pyro", "hydro", "anemo", "electro", "dendro", "cryo", "geo"]
TRAVELER_IDS = {"10000005", "10000007"}


def main():
    with open(SRC, "r", encoding="utf-8") as f:
        data = json.load(f)
    chars = data["characters"]
    rows = {}
    icon_map = {}
    for c in chars:
        cid = str(c["id"])
        name = c["name"]
        if "-" in cid:  # 旅行者形如 10000005-pyro
            base = cid.split("-", 1)[0]
            if base in TRAVELER_IDS:
                rows[base] = (name, 9)
                icon_map[c.get("icon")] = (name, 9)
            continue
        elem = ELEM_KEYS.index(c["element"])
        rows[cid] = (name, elem)
        icon_map[c.get("icon")] = (name, elem)

    # 试玩角色（100009xx）：按 sideIconName == 本体 icon 继承名字和元素
    if os.path.exists(TRIAL_SRC):
        with open(TRIAL_SRC, "r", encoding="utf-8") as f:
            trials = json.load(f)["trial_avatars"]
        for t in trials:
            hit = icon_map.get(t.get("side_icon"))
            if hit is None:
                print("  [warn] trial %s side_icon=%r 在 characters.json 里找不到匹配" % (t.get("id"), t.get("side_icon")))
                continue
            name, elem = hit
            label = name if elem == 9 else "%s·试用" % name
            rows[str(t["id"])] = (label, elem)

    lines = [
        "//! 自动生成：tools/gen_avatar_table.py ← data/characters.json + data/trial_avatars.json —— 不要手改。",
        "//! (avatarId, 名字, 元素索引)；元素 0..6 对应 ELEMENT_KEYS，9 = 旅行者（ELEM_TRAVELER）。",
        "//! 100009xx = 剧情/活动试玩角色（本体复制行，名字带「·试用」）。",
        "",
        "pub static AVATAR_TABLE: &[(u32, &str, u8)] = &[",
    ]
    for cid, (name, elem) in sorted(rows.items(), key=lambda kv: int(kv[0])):
        lines.append('    (%s, "%s", %d),' % (cid, name, elem))
    lines.append("];")
    lines.append("")
    with open(DST, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines))
    print("wrote", DST, "rows:", len(rows))


if __name__ == "__main__":
    main()