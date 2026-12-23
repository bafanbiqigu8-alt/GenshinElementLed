# -*- coding: utf-8 -*-
"""把 data/characters.json + data/avatars/*.png 导出成原生 DLL 可内嵌的 templates.bin。

格式（小端）：
  magic  "GLET" (4 bytes)
  u32    version = 2
  u32    count
  u32    s_min, s_max        # 预计算裁剪中心表覆盖的缩放尺寸 S 范围（闭区间）
  u32    table_offset        # 表块在文件中的字节偏移
  重复 count 次：
    u8   element_id  (0 pyro, 1 hydro, 2 anemo, 3 electro, 4 dendro, 5 cryo, 6 geo, 9 旅行者)
    u32  name_len, name (utf-8)
    u32  w, u32 h (=128)
    w*h*4 像素，BGRA（与 cv2.imread(IMREAD_UNCHANGED) 一致）
  表块（table_offset 起）：count * (s_max - s_min + 1) 个 (i16 cx, i16 cy)
    由 Python 端 cv2.resize(INTER_AREA) + alpha>40 包围盒中心算出的裁剪中心，
    用来消除 Rust 缩放与 cv2 在阈值边界上 ±1 舍入造成的 1px 错位。
"""
from __future__ import annotations

import json
import struct
import sys
from pathlib import Path

import cv2
import numpy as np

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "data"
OUT = Path(__file__).resolve().parents[1] / "native" / "assets" / "templates.bin"
ELEMENTS = ["pyro", "hydro", "anemo", "electro", "dendro", "cryo", "geo"]
S_MIN = 24
S_MAX = 440


def canvas_center(img: np.ndarray, s: int) -> tuple[int, int]:
    """复刻 detector._canvas 的裁剪中心计算（Python 侧，用 cv2 的结果为准）。"""
    resized = cv2.resize(img, (s, s), interpolation=cv2.INTER_AREA)
    ys, xs = np.where(resized[:, :, 3] > 40)
    if xs.size == 0:
        return s // 2, s // 2
    return (int(xs.min()) + int(xs.max())) // 2, (int(ys.min()) + int(ys.max())) // 2


def main() -> int:
    raw = json.loads((DATA / "characters.json").read_text(encoding="utf-8"))
    # 普通角色全部导出；旅行者（空/荧）按元素重复 14 条，但侧脸头像每种性别只有一张：
    # 各导出 1 条身份模板，element_id=9（ELEM_TRAVELER），灯色由 ini 的 traveler_element 决定。
    chars = []
    seen_traveler = set()
    for c in raw["characters"]:
        if "PlayerBoy" in c["icon"] or "PlayerGirl" in c["icon"]:
            if c["icon"] in seen_traveler:
                continue
            seen_traveler.add(c["icon"])
            chars.append({
                **c,
                "name": "旅行者·空" if "PlayerBoy" in c["icon"] else "旅行者·荧",
                "_traveler": True,
            })
        else:
            chars.append(c)
    blobs = []
    table = bytearray()
    for c in chars:
        img = cv2.imread(str(DATA / c["file"]), cv2.IMREAD_UNCHANGED)
        if img is None:
            raise FileNotFoundError(c["file"])
        if img.shape != (128, 128, 4) or img.dtype != np.uint8:
            raise ValueError(f"unexpected avatar shape {c['file']}: {img.shape} {img.dtype}")
        if c.get("_traveler"):
            element_id = 9
        else:
            if c["element"] not in ELEMENTS:
                raise ValueError(f"unknown element {c['element']} for {c['name']}")
            element_id = ELEMENTS.index(c["element"])
        name = c["name"].encode("utf-8")
        blobs.append(struct.pack("<B I", element_id, len(name)) + name
                     + struct.pack("<I I", 128, 128) + img.tobytes())
        for s in range(S_MIN, S_MAX + 1):
            cx, cy = canvas_center(img, s)
            table += struct.pack("<hh", cx, cy)

    header = b"GLET" + struct.pack("<IIIII", 2, len(blobs), S_MIN, S_MAX, 0)
    table_offset = len(header) + sum(len(b) for b in blobs)
    header = b"GLET" + struct.pack("<IIIII", 2, len(blobs), S_MIN, S_MAX, table_offset)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    with open(OUT, "wb") as f:
        f.write(header)
        for b in blobs:
            f.write(b)
        f.write(table)
    print(f"导出 {len(blobs)} 个角色模板 + 裁剪中心表 S∈[{S_MIN},{S_MAX}] -> {OUT} "
          f"({OUT.stat().st_size / 1048576:.2f} MiB)")
    return 0


if __name__ == "__main__":
    sys.exit(main())