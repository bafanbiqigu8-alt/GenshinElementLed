# -*- coding: utf-8 -*-
"""精确测量：手柄模式队伍栏头像的位置/尺寸，对比键盘模式。"""
import sys
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import cv2, numpy as np
from genshin_led.detector import ElementDetector

def imread(p):
    return cv2.imdecode(np.fromfile(str(p), dtype=np.uint8), cv2.IMREAD_COLOR)

d = ElementDetector(min_score=0.80)
by_name = {c["name"]: c for c in d.chars}
print("icon keys sample:", [k for k in ("娜维娅", "钟离", "夜兰", "琴") if k in by_name], "| missing:", [k for k in ("娜维娅", "钟离", "夜兰", "琴") if k not in by_name])
for n in ("娜维娅", "钟离", "夜兰", "琴"):
    if n in by_name:
        print("  ", n, by_name[n]["element"], by_name[n]["icon"])

def search(det, frame, icon_name, wx0, wx1, wy0, wy1, s_lo=70, s_hi=175, step=2, topn=4):
    """在给定窗口里暴力搜 icon 的尺寸与位置，返回 topn (score,S,cx,cy)"""
    H, W = frame.shape[:2]
    c = next(c for c in det.chars if c["name"] == icon_name)
    out = []
    for S in range(s_lo, s_hi + 1, step):
        m = max(6, int(round(12 * H / 1080)))
        x0 = wx0 - S // 2 - m; y0 = wy0 - S // 2 - m
        x1 = wx1 + S // 2 + m; y1 = wy1 + S // 2 + m
        x0 = max(0, x0); y0 = max(0, y0); x1 = min(W, x1); y1 = min(H, y1)
        win = frame[y0:y1, x0:x1]
        if win.shape[0] <= S or win.shape[1] <= S:
            continue
        can = det._canvas(c["icon"], S)
        alpha = (can[:, :, 3] > 128).astype(np.uint8) * 255
        res = cv2.matchTemplate(win, np.ascontiguousarray(can[:, :, :3]), cv2.TM_CCOEFF_NORMED, mask=alpha)
        _, mx, _, loc = cv2.minMaxLoc(res)
        out.append((float(mx), S, x0 + loc[0] + S // 2, y0 + loc[1] + S // 2))
    out.sort(key=lambda t: -t[0])
    # 去重：同一 (S,cx,cy) 附近只留最高
    picked = []
    for sc, S, cx, cy in out:
        if all(abs(S - p[1]) > 6 or abs(cx - p[2]) > 10 or abs(cy - p[3]) > 10 for p in picked):
            picked.append((sc, S, cx, cy))
        if len(picked) >= topn:
            break
    return picked

print("\n===== 键盘模式帧 calibrate_latest.png =====")
kb = imread(ROOT / "captures" / "calibrate_latest.png")
print("shape:", kb.shape)
det = d.detect(kb)
print("detect ->", det.element, det.name, round(det.score, 3), "box:", det.box, "verified:", {k: v for k, v in (d._verified or {}).items() if k != "char"})
for n, wy in (("娜维娅", 480), ("夜兰", 600), ("琴", 720)):
    r = search(d, kb, n, 2250, 2450, wy - 40, wy + 40, 80, 160, 2, 3)
    print(f"  {n}: ", [(round(s, 3), S, cx, cy) for s, S, cx, cy in r])

print("\n===== 手柄模式帧 live_now.png =====")
ct = imread(ROOT / "captures" / "live_now.png")
print("shape:", ct.shape)
for n, (ya, yb) in (("娜维娅", (530, 670)), ("钟离", (420, 545)), ("夜兰", (640, 750)), ("琴", (750, 860))):
    r = search(d, ct, n, 2230, 2420, ya, yb, 70, 160, 2, 4)
    print(f"  {n}: ", [(round(s, 3), S, cx, cy) for s, S, cx, cy in r])