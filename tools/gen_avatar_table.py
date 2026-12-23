#!/usr/bin/env python3
"""从 data/characters.json 生成 Rust 静态表 `HutaoPlugin/native/src/avatar_table.rs`。

表项：(avatarId, 名字, 元素索引)
  - 元素索引 0..6 对应 templates::ELEMENT_KEYS: pyro hydro anemo electro dendro cryo geo
  - 9 = ELEM_TRAVELER（旅行者：10000005 空 / 10000007 荧，元素由 ini 的 traveler_element 决定）

用法： python tools/gen_avatar_table.py
"""
import json
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "data", "characters.json")
DST = os.path.join(ROOT, "HutaoPlugin", "native", "src", "avatar_table.rs")

ELEM_KEYS = ["pyro", "hydro", "anemo", "electro", "dendro", "cryo", "geo"]
TRAVELER_IDS = {"10000005", "10000007"}


def main():
    with open(SRC, "r", encoding="utf-8") as f:
        data = json.load(f)
    chars = data["characters"]
    rows = {}
    for c in chars:
        cid = str(c["id"])
        name = c["name"]
        if "-" in cid:  # 旅行者形如 10000005-pyro
            base = cid.split("-", 1)[0]
            if base in TRAVELER_IDS:
                rows[base] = (name, 9)
            continue
        elem = ELEM_KEYS.index(c["element"])
        rows[cid] = (name, elem)

    lines = [
        "//! 自动生成：tools/gen_avatar_table.py ← data/characters.json —— 不要手改。",
        "//! (avatarId, 名字, 元素索引)；元素 0..6 对应 ELEMENT_KEYS，9 = 旅行者（ELEM_TRAVELER）。",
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