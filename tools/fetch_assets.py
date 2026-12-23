# -*- coding: utf-8 -*-
"""下载原神角色「侧脸头像」模板与元素映射表。

数据来源：
  - 角色列表 / 元素 / 武器类型 / 图标名：https://gi.yatta.moe/api/v2/chs/avatar （Project Amber，中文）
  - 头像图片：https://enka.network/ui/<UI_AvatarIcon_Side_xxx>.png

用法：
  python tools/fetch_assets.py          # 增量更新（只下没下过的）
  python tools/fetch_assets.py --force  # 强制重下
"""
from __future__ import annotations

import argparse
import json
import sys
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA_DIR = ROOT / "data"
AVATAR_DIR = DATA_DIR / "avatars"
CHAR_FILE = DATA_DIR / "characters.json"

AVATAR_API = "https://gi.yatta.moe/api/v2/chs/avatar"
ENKA_UI = "https://enka.network/ui/{name}.png"
UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) GenshinElementLed/1.0"

# yatta 的 weaponType 字段 → 游戏内武器类型键（再映射到 avatar_table 的武器索引见 gen_avatar_table.py）
WEAPON_MAP = {
    "WEAPON_SWORD_ONE_HAND": "sword",
    "WEAPON_CLAYMORE": "claymore",
    "WEAPON_POLE": "polearm",
    "WEAPON_CATALYST": "catalyst",
    "WEAPON_BOW": "bow",
}

# yatta 的 element 字段 → 游戏内元素英文键
ELEMENT_MAP = {
    "Fire": "pyro",
    "Water": "hydro",
    "Wind": "anemo",
    "Electric": "electro",
    "Grass": "dendro",
    "Ice": "cryo",
    "Rock": "geo",
}


def http_get(url: str, timeout: int = 30) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


def download_avatar(side: str, out: Path, force: bool) -> str:
    """返回 'cached' / 'ok' / 错误信息"""
    if not force and out.exists() and out.stat().st_size > 1000:
        return "cached"
    last = None
    for attempt in range(3):
        try:
            data = http_get(ENKA_UI.format(name=side))
            if not data.startswith(b"\x89PNG"):
                raise ValueError("not png")
            tmp = out.with_suffix(".part")
            tmp.write_bytes(data)
            tmp.replace(out)
            return "ok"
        except Exception as e:  # noqa: BLE001
            last = e
            time.sleep(0.5 * (attempt + 1))
    return f"失败: {last}"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--force", action="store_true")
    args = ap.parse_args()

    AVATAR_DIR.mkdir(parents=True, exist_ok=True)

    print("拉取角色列表 ...")
    raw = json.loads(http_get(AVATAR_API))
    items = raw["data"]["items"]

    chars, skipped, tasks = [], [], []
    for av in items.values():
        element = ELEMENT_MAP.get(av.get("element") or "")
        icon = av.get("icon")  # e.g. UI_AvatarIcon_Ayaka
        if not element or not icon:
            skipped.append((av.get("name"), av.get("element")))
            continue
        if icon.startswith("UI_AvatarIcon_"):
            side = "UI_AvatarIcon_Side_" + icon[len("UI_AvatarIcon_"):]
        else:
            skipped.append((av.get("name"), av.get("icon")))
            continue
        out = AVATAR_DIR / f"{side}.png"
        weapon = WEAPON_MAP.get(av.get("weaponType") or "", "unknown")
        chars.append({"id": av.get("id"), "name": av.get("name"), "element": element,
                      "weapon": weapon, "icon": side, "file": f"avatars/{side}.png"})
        tasks.append((side, out))

    print(f"共 {len(chars)} 个头像，开始下载/校验 ...")
    ok = cached = 0
    failed = []
    with ThreadPoolExecutor(max_workers=12) as pool:
        futs = {pool.submit(download_avatar, side, out, args.force): side for side, out in tasks}
        for i, fut in enumerate(as_completed(futs), 1):
            side = futs[fut]
            res = fut.result()
            if res == "ok":
                ok += 1
            elif res == "cached":
                cached += 1
            else:
                failed.append((side, res))
            if i % 25 == 0 or i == len(futs):
                print(f"  {i}/{len(futs)}  新下载 {ok}  已有 {cached}  失败 {len(failed)}")

    # 移除下载失败的条目，避免启动时找不到文件
    bad_icons = {s for s, _ in failed}
    chars = [c for c in chars if c["icon"] not in bad_icons]

    payload = {
        "source": {"avatars": AVATAR_API, "images": "https://enka.network/ui/"},
        "updated_at": time.strftime("%Y-%m-%d %H:%M:%S"),
        "count": len(chars),
        "characters": chars,
    }
    CHAR_FILE.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")

    print(f"完成：{len(chars)} 个角色，新下载 {ok}，已有 {cached}")
    if failed:
        print("失败：", failed)
    if skipped:
        print("跳过：", skipped)
    from collections import Counter

    print("元素统计：", dict(Counter(c["element"] for c in chars)))
    print("武器统计：", dict(Counter(c["weapon"] for c in chars)))
    return 0


if __name__ == "__main__":
    sys.exit(main())