# -*- coding: utf-8 -*-
"""在用户发来的第二张手柄模式截图（user_shot_0053.png）上复测同一套几何。"""
import sys
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import cv2, numpy as np
from genshin_led.detector import ElementDetector
from importlib import import_module
sys.path.insert(0, str(ROOT / "tmp"))
from measure_ctrl import search, imread  # 复用

d = ElementDetector(min_score=0.80)
ct = imread(ROOT / "captures" / "user_shot_0053.png")
print("shape:", ct.shape)
for n, (ya, yb) in (("娜维娅", (530, 640)), ("钟离", (420, 540)), ("夜兰", (640, 745)), ("琴", (750, 860))):
    r = search(d, ct, n, 2230, 2420, ya, yb, 70, 160, 2, 4)
    print(f"  {n}: ", [(round(s, 3), S, cx, cy) for s, S, cx, cy in r])

# 行白像素（手柄布局候选参数）：row_y = (0.3313 + 0.0710*i)*H
H, W = ct.shape[:2]
print("row metrics on user shot (x name [W-0.245H, W-0.155H], badge [W-0.0444H±0.014H]):")
for i in range(4):
    y = (0.3313 + 0.0710 * i) * H
    nx0, nx1 = int(W - 0.245 * H), int(W - 0.155 * H)
    ny0, ny1 = int(y - 0.026 * H), int(y + 0.012 * H)
    p = ct[ny0:ny1, nx0:nx1].astype(np.int16)
    mn = p.min(2); mx = p.max(2); nw = int(((mn > 190) & ((mx - mn) < 45)).sum())
    bx = int(W - 0.0444 * H); bw = int(0.014 * H); bv = int(0.013 * H)
    bp = ct[int(y - bv):int(y + bv), bx - bw:bx + bw].astype(np.int16)
    bmn = bp.min(2); bmx = bp.max(2); bd = int(((bmn > 190) & ((bmx - bmn) < 40)).sum())
    print(f"  row{i} y={y:.1f} name_white={nw} ({nw/(H/1080)**2:.0f} norm) badge_white={bd}")