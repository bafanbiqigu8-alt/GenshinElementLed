# -*- coding: utf-8 -*-
"""临时分析脚本 3：完整验证 4 行白度 + 活跃行头像分类（多张真实截图）。"""
import json
from pathlib import Path

import cv2
import numpy as np

ROOT = Path(r"D:\GenshinElementLed")
DATA = ROOT / "data"
TMP = ROOT / "tmp"
chars = json.loads((DATA / "characters.json").read_text(encoding="utf-8"))["characters"]
chars = [c for c in chars if "PlayerBoy" not in c["icon"] and "PlayerGirl" not in c["icon"]]


def make_canvas(icon, S):
    img = cv2.imread(str(DATA / "avatars" / f"{icon}.png"), cv2.IMREAD_UNCHANGED)
    img = cv2.resize(img, (S, S), interpolation=cv2.INTER_AREA)
    ys, xs = np.where(img[:, :, 3] > 40)
    cx, cy = (xs.min() + xs.max()) // 2, (ys.min() + ys.max()) // 2
    pad = S
    big = cv2.copyMakeBorder(img, pad, pad, pad, pad, cv2.BORDER_CONSTANT, value=(0, 0, 0, 0))
    return big[pad + cy - S // 2: pad + cy + S // 2, pad + cx - S // 2: pad + cx + S // 2]


def make_templates(S, N=44):
    out = []
    for c in chars:
        can = make_canvas(c["icon"], S)
        rgb = cv2.cvtColor(cv2.resize(can[:, :, :3], (N, N), interpolation=cv2.INTER_AREA), cv2.COLOR_BGR2RGB).astype(np.float32)
        a = (cv2.resize(can[:, :, 3], (N, N), interpolation=cv2.INTER_AREA) > 235).astype(np.uint8)
        a = cv2.erode(a, np.ones((3, 3), np.uint8), 1).astype(bool)
        v = rgb[a]
        v = v - v.mean(axis=0, keepdims=True)
        n = np.linalg.norm(v) + 1e-6
        out.append((c["name"], c["element"], c["icon"], v / n, a))
    return out


def classify(frame, cx, cy, S, templates, shifts=(-12, -8, -4, 0, 4, 8, 12), N=44):
    H, W = frame.shape[:2]
    best = {}
    for dx in shifts:
        for dy in shifts:
            x0 = int(round(cx + dx - S / 2)); y0 = int(round(cy + dy - S / 2))
            if x0 < 0 or y0 < 0 or x0 + S > W or y0 + S > H:
                continue
            crop = frame[y0:y0 + S, x0:x0 + S]
            cs = cv2.cvtColor(cv2.resize(crop, (N, N), interpolation=cv2.INTER_AREA), cv2.COLOR_BGR2RGB).astype(np.float32)
            for name, elem, icon, tvec, mask in templates:
                v = cs[mask]
                v = v - v.mean(axis=0, keepdims=True)
                sc = float((v * tvec).sum() / (np.linalg.norm(v) + 1e-6))
                if sc > best.get(icon, (-9,))[0]:
                    best[icon] = (sc, name, elem, dx, dy)
    ranking = sorted([(v[0], v[1], v[2], v[3], v[4]) for v in best.values()], reverse=True)
    return ranking


for shot, active_idx in [("hud_gf2.jpg", 0), ("hud_gf.jpg", 0), ("hud_pb.jpg", 1)]:
    frame = cv2.imread(str(TMP / shot))
    H, W = frame.shape[:2]
    S = int(round(0.0704 * H))
    templates = make_templates(S)
    print("=" * 78)
    print(shot, "active_idx=", active_idx)
    row_y = [0.3306 * H + 0.0847 * H * i for i in range(4)]
    scores = []
    for i, cy in enumerate(row_y):
        x0, x1 = int(W - 0.245 * H), int(W - 0.155 * H)
        y0, y1 = int(cy - 0.026 * H), int(cy + 0.012 * H)
        patch = frame[y0:y1, x0:x1].astype(np.int16)
        mn = patch.min(axis=2); mx = patch.max(axis=2)
        cnt = int(((mn > 190) & ((mx - mn) < 45)).sum())
        scores.append(cnt)
        print(f"  row{i+1} y={cy:.0f} name_white={cnt}")
    best_row = int(np.argmax(scores))
    print("  -> detected active row:", best_row + 1, "(expect", active_idx + 1, ")")
    cy = row_y[best_row] - 0.0046 * H
    ranking = classify(frame, W - 0.112 * H, cy, S, templates)
    for sc, name, elem, dx, dy in ranking[:5]:
        print(f"     {name:<6} {elem:<8} score={sc:.3f} shift=({dx},{dy})")