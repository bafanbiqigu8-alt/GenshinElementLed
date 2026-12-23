# -*- coding: utf-8 -*-
"""沿行方向打印亮度剖面：找手柄模式「高亮横幅」的稳定特征。"""
import sys
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import cv2, numpy as np

def imread(p):
    return cv2.imdecode(np.fromfile(str(p), dtype=np.uint8), cv2.IMREAD_COLOR)

def profile(img, name):
    H, W = img.shape[:2]
    print(f"\n==== {name} ({W}x{H}) ====")
    ys = [(0.3313 + 0.0710 * i) * H for i in range(4)]
    xs = list(range(int(W - 0.34 * H), int(W - 0.06 * H), int(0.02 * H)))
    print("x bins (距右缘/H):", [round((W - x) / H, 3) for x in xs])
    for i, y in enumerate(ys):
        band = img[int(y - 0.008 * H):int(y + 0.008 * H), :, :].astype(np.float32)
        lum = band.mean(axis=(0, 2))  # per-column mean luminance
        vals = []
        for x in xs:
            seg = lum[x: x + int(0.02 * H)]
            vals.append(int(seg.mean()))
        print(f" row{i} y={y:.0f}:", vals)
    # 垂直剖面：在 x = W-0.225H（名字左侧区域）和 W-0.205H 处逐行亮度
    for k in (0.225, 0.205, 0.18):
        x = int(W - k * H)
        col = img[:, x - 4:x + 4].astype(np.float32).mean(axis=(1, 2))
        ys_all = range(int(0.30 * H), int(0.60 * H), int(0.01 * H))
        print(f" col x=W-{k}H luminance every 0.01H:", [int(col[y - 3:y + 3].mean()) for y in ys_all])

for fn in ("live_now.png", "user_shot_0053.png"):
    profile(imread(ROOT / "captures" / fn), fn)