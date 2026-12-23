# -*- coding: utf-8 -*-
"""临时分析脚本 2：验证 (1) 以 alpha 包围盒居中的模板匹配；(2) 活跃行名字白度。"""
import json
from pathlib import Path

import cv2
import numpy as np

ROOT = Path(r"D:\GenshinElementLed")
DATA = ROOT / "data"
TMP = ROOT / "tmp"
chars = json.loads((DATA / "characters.json").read_text(encoding="utf-8"))["characters"]
# 排除旅行者（同图标多元素）
chars = [c for c in chars if "PlayerBoy" not in c["icon"] and "PlayerGirl" not in c["icon"]]

S = 76  # 1080p 下的头像裁剪框


def make_canvas(icon, S=S):
    img = cv2.imread(str(DATA / "avatars" / f"{icon}.png"), cv2.IMREAD_UNCHANGED)
    img = cv2.resize(img, (S, S), interpolation=cv2.INTER_AREA)
    a = img[:, :, 3] > 40
    ys, xs = np.where(a)
    cx, cy = (xs.min() + xs.max()) // 2, (ys.min() + ys.max()) // 2
    # 取以 bbox 中心为中心的 SxS 窗口（越界补 0）
    pad = S
    big = cv2.copyMakeBorder(img, pad, pad, pad, pad, cv2.BORDER_CONSTANT, value=(0, 0, 0, 0))
    win = big[pad + cy - S // 2: pad + cy + S // 2, pad + cx - S // 2: pad + cx + S // 2]
    return win


def search(frame, canvas, cx, cy, half=48):
    H, W = frame.shape[:2]
    x0, y0 = max(0, cx - half), max(0, cy - half)
    x1, y1 = min(W, cx + half), min(H, cy + half)
    win = frame[y0:y1, x0:x1]
    alpha = (canvas[:, :, 3] > 128).astype(np.uint8) * 255
    res = cv2.matchTemplate(win, canvas[:, :, :3], cv2.TM_CCOEFF_NORMED, mask=alpha)
    _, mx, _, loc = cv2.minMaxLoc(res)
    return mx, x0 + loc[0] + S // 2, y0 + loc[1] + S // 2


for shot, expect in [("hud_gf2.jpg", ["Fischl", "Barbara", "Ambor", "Noel"]),
                     ("hud_gf.jpg", ["Fischl", "Barbara", "Ambor", "Noel"])]:
    frame = cv2.imread(str(TMP / shot))
    H, W = frame.shape[:2]
    print("=" * 78)
    print(shot)
    for i, icon in enumerate(expect):
        c = next(x for x in chars if x["icon"] == f"UI_AvatarIcon_Side_{icon}")
        canvas = make_canvas(c["icon"])
        # 期望位置：行中心 y = 357 + 91.5*i，头像中心 x = 1798
        sc, mx, my = search(frame, canvas, 1798, int(357 + 91.5 * i))
        # 名字区白度
        x0, x1 = int(W - 0.245 * H), int(W - 0.155 * H)
        y0, y1 = int((357 + 91.5 * i) - 0.026 * H), int((357 + 91.5 * i) + 0.012 * H)
        patch = frame[y0:y1, x0:x1].astype(np.int16)
        mn = patch.min(axis=2); mx3 = patch.max(axis=2)
        white = (mn > 190) & ((mx3 - mn) < 45)
        print(f" slot{i+1} {c['name']:<4}({c['element']:<7}) match ncc={sc:.3f} art_center=({mx},{my}) "
              f"norm=({mx/W:.4f},{my/H:.4f}) | name_white={int(white.sum()):4d} p99minch={int(np.percentile(mn,99))}")