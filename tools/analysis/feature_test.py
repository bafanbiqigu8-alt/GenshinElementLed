# -*- coding: utf-8 -*-
"""候选特征对比：手柄模式下如何稳定找出「高亮横幅」所在行。"""
import sys
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import cv2, numpy as np

def imread(p):
    return cv2.imdecode(np.fromfile(str(p), dtype=np.uint8), cv2.IMREAD_COLOR)

def lum_of(img):
    f = img.astype(np.float32)
    return 0.114 * f[:, :, 0] + 0.587 * f[:, :, 1] + 0.299 * f[:, :, 2]

def metrics(img, ys, x_left, x_right, tag):
    H, W = img.shape[:2]
    L = lum_of(img)
    print(f"\n== {tag}")
    f = img.astype(np.int16); mn = f.min(2); mx = f.max(2)
    low_sat = (mx - mn) < 45
    crisp_white = (mn > 225) & low_sat
    for i, y in enumerate(ys):
        y0, y1 = int(y - 0.014 * H), int(y + 0.014 * H)
        u0, u1 = int(y - 0.048 * H), int(y - 0.032 * H)
        d0, d1 = int(y + 0.032 * H), int(y + 0.048 * H)
        A = L[y0:y1, x_left:x_right]; U = L[u0:u1, x_left:x_right]; D = L[d0:d1, x_left:x_right]
        s1 = A.mean() - 0.5 * (U.mean() + D.mean())
        wA = crisp_white[y0:y1, x_left:x_right].sum()
        wU = crisp_white[u0:u1, x_left:x_right].sum(); wD = crisp_white[d0:d1, x_left:x_right].sum()
        s2 = wA - 0.5 * (wU + wD)
        # 亮度高出局部参考的像素数（逐像素对比上下参考带同列均值）
        thr = L[y0:y1, x_left:x_right] - 0.5 * (cv2.resize(U, (x_right - x_left, y1 - y0)) + cv2.resize(D, (x_right - x_left, y1 - y0))) > 45
        print(f"  row{i}: mean_diff={s1:6.1f}  crisp_white={int(wA):5d} (up {int(wU)}, dn {int(wD)})  diff>45 frac={thr.mean():.3f}")

# 手柄帧：横幅/名字主体在 x∈[W-0.27H, W-0.15H]（约 2171..2344）
ct1 = imread(ROOT / "captures" / "live_now.png"); H = ct1.shape[0]; W = ct1.shape[1]
ys_pad = [(0.3313 + 0.0710 * i) * H for i in range(4)]
metrics(ct1, ys_pad, int(W - 0.27 * H), int(W - 0.15 * H), "live_now 手柄（活跃=row1 娜维娅）")
ct2 = imread(ROOT / "captures" / "user_shot_0053.png")
metrics(ct2, ys_pad, int(W - 0.27 * H), int(W - 0.15 * H), "user_shot 手柄（活跃=row1 娜维娅）")
# 键盘帧对照：用键盘行几何
kb = imread(ROOT / "captures" / "calibrate_latest.png")
ys_kb = [(0.3306 + 0.0847 * i) * H for i in range(4)]
metrics(kb, ys_kb, int(W - 0.27 * H), int(W - 0.15 * H), "calibrate_latest 键盘（活跃=row0 娜维娅）")