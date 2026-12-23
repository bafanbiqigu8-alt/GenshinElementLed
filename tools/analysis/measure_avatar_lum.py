# -*- coding: utf-8 -*-
"""测量手柄模式下 4 行头像中心区的亮度/饱和度，看能否区分「亮=在场 / 暗=后台」。"""
import sys
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import cv2, numpy as np

def imread(p):
    return cv2.imdecode(np.fromfile(str(p), dtype=np.uint8), cv2.IMREAD_COLOR)

def stats(img, cx, cy, r):
    H, W = img.shape[:2]
    yy, xx = np.mgrid[0:H, 0:W]
    # 用局部窗口避免全图大数组
    x0, x1 = int(cx - r), int(cx + r + 1); y0, y1 = int(cy - r), int(cy + r + 1)
    patch = img[y0:y1, x0:x1].astype(np.float32)
    gy, gx = np.mgrid[y0:y1, x0:x1]
    m = ((gx - cx) ** 2 + (gy - cy) ** 2) <= r * r
    px = patch[m]
    lum = 0.114 * px[:, 0] + 0.587 * px[:, 1] + 0.299 * px[:, 2]
    sat = (px.max(1) - px.min(1)) / np.maximum(px.max(1), 1)
    return round(float(lum.mean()), 1), round(float(sat.mean()), 3), round(float(np.median(lum)), 1)

for fn, rows in (
    ("live_now.png", [(2285, 577), (2301, 477), (2305, 682), (2311, 784)]),
    ("user_shot_0053.png", [(2311, 577), (2327, 477), (2331, 682), (2338, 784)]),
):
    img = imread(ROOT / "captures" / fn)
    H = img.shape[0]
    print(f"\n== {fn} （第1个是活跃行 娜维娅）")
    for r_k in (0.016, 0.022, 0.030):
        vals = [stats(img, cx, cy, r_k * H) for cx, cy in rows]
        print(f"  r={r_k}H  (lum,sat,medlum): ", vals)

for fn, rows in (("calibrate_latest.png", [(2383, 477), (2407, 604), (2415, 726)]),):
    img = imread(ROOT / "captures" / fn)
    H = img.shape[0]
    print(f"\n== {fn} 键盘模式（第1个是活跃行 娜维娅）")
    for r_k in (0.016, 0.022, 0.030):
        vals = [stats(img, cx, cy, r_k * H) for cx, cy in rows]
        print(f"  r={r_k}H  (lum,sat,medlum): ", vals)