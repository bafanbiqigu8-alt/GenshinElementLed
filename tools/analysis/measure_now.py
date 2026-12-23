# -*- coding: utf-8 -*-
"""在最新抓到的实时帧上暴力定位各头像，看行位置是否与标定一致（是否处于滑动动画中）。"""
import sys
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT)); sys.path.insert(0, str(ROOT / "tmp"))
from genshin_led.detector import ElementDetector
from measure_ctrl import search, imread

d = ElementDetector(min_score=0.80)
f = imread(ROOT / "captures" / "live_now2.png")
print("shape:", f.shape)
for n, (ya, yb) in (("夜兰", (560, 700)), ("娜维娅", (430, 590)), ("钟离", (360, 500)), ("琴", (660, 800))):
    r = search(d, f, n, 2200, 2480, ya, yb, 80, 140, 2, 3)
    print(f"  {n}: ", [(round(s, 3), S, cx, cy) for s, S, cx, cy in r])
# 行白色段
import numpy as np, cv2
H, W = f.shape[:2]
p = f[300:900, 2150:2400].astype(np.int16)
mn = p.min(2); mx = p.max(2)
w = ((mn > 190) & ((mx - mn) < 45)).sum(axis=1)
segs = []; ins = False
for i, v in enumerate(w):
    if v >= 3 and not ins: s = i; ins = True
    elif v < 3 and ins: segs.append((300 + s, 300 + i, int(w[s:i].sum()))); ins = False
if ins: segs.append((300 + s, 900, int(w[s:].sum())))
print("白色段(y):", segs)