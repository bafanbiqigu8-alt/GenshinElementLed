# -*- coding: utf-8 -*-
"""分析手柄模式 UI（live_now.png）与键盘模式 UI（calibrate_latest.png）队伍栏布局差异。"""
import sys
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import cv2, numpy as np

def imread(p):
    return cv2.imdecode(np.fromfile(str(p), dtype=np.uint8), cv2.IMREAD_COLOR)

def grid_crop(img, x0, y0, x1, y1, step, out, scale=1.0):
    c = img[y0:y1, x0:x1].copy()
    for gx in range((x0 // step + 1) * step, x1, step):
        col = (0, 255, 255) if gx % 100 == 0 else (0, 120, 120)
        cv2.line(c, (gx - x0, 0), (gx - x0, c.shape[0]), col, 1)
        if gx % 100 == 0:
            cv2.putText(c, str(gx), (gx - x0 + 2, 14), cv2.FONT_HERSHEY_SIMPLEX, 0.42, (0, 255, 255), 1, cv2.LINE_AA)
    for gy in range((y0 // step + 1) * step, y1, step):
        col = (0, 255, 255) if gy % 100 == 0 else (0, 120, 120)
        cv2.line(c, (0, gy - y0), (c.shape[1], gy - y0), col, 1)
        if gy % 100 == 0:
            cv2.putText(c, str(gy), (2, gy - y0 - 3), cv2.FONT_HERSHEY_SIMPLEX, 0.42, (0, 255, 255), 1, cv2.LINE_AA)
    if scale != 1.0:
        c = cv2.resize(c, None, fx=scale, fy=scale, interpolation=cv2.INTER_AREA)
    ok, buf = cv2.imencode(".png", c); buf.tofile(str(out))

ctrl = imread(ROOT / "captures" / "live_now.png")
kb = imread(ROOT / "captures" / "calibrate_latest.png")
print("controller frame", ctrl.shape, " keyboard frame", kb.shape)
grid_crop(ctrl, 1950, 420, 2560, 860, 50, ROOT / "captures" / "_grid_ctrl.png")
grid_crop(kb, 1950, 420, 2560, 900, 50, ROOT / "captures" / "_grid_kb.png")

def white_rows(img, name, xa, xb, y0, y1):
    p = img[y0:y1, xa:xb].astype(np.int16)
    mn = p.min(axis=2); mx = p.max(axis=2)
    w = ((mn > 190) & ((mx - mn) < 45)).sum(axis=1)
    # 按连续段打印
    segs = []
    in_seg = False
    for i, v in enumerate(w):
        if v >= 3 and not in_seg:
            s = i; in_seg = True
        elif v < 3 and in_seg:
            segs.append((y0 + s, y0 + i, int(w[s:i].sum()))); in_seg = False
    if in_seg:
        segs.append((y0 + s, y1, int(w[s:].sum())))
    print(f"{name}: x[{xa},{xb}) 白色段(y起,y止,像素数):", segs)

print("---- 键盘模式 ----")
white_rows(kb, "名字区 x[2130,2380]", 2130, 2380, 400, 950)
white_rows(kb, "编号牌 x[2446,2506]", 2446, 2506, 400, 950)
print("---- 手柄模式 ----")
white_rows(ctrl, "名字区 x[2130,2380]", 2130, 2380, 400, 900)
white_rows(ctrl, "十字键区 x[2446,2530]", 2446, 2530, 400, 900)

# 行亮度剖面：右侧整条的平均亮度
def brightness_profile(img, name, xa, xb, y0, y1):
    g = img[y0:y1, xa:xb].astype(np.float32).mean(axis=(1, 2))
    # 平滑
    k = np.ones(9) / 9.0
    gs = np.convolve(g, k, mode="same")
    peaks = []
    for i in range(5, len(gs) - 5):
        if gs[i] == gs[i-5:i+6].max() and gs[i] > gs.mean() * 0.8:
            peaks.append((y0 + i, round(float(gs[i]), 1)))
    print(f"{name} x[{xa},{xb}) 亮度峰:", peaks[:12])

brightness_profile(ctrl, "手柄-头像列", 2220, 2420, 420, 860)
brightness_profile(kb, "键盘-头像列", 2280, 2480, 420, 900)