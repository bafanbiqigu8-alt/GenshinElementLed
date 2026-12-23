# -*- coding: utf-8 -*-
"""临时分析脚本：在真实 HUD 截图上验证模板匹配 / 活跃角色检测的参数。"""
import json
from pathlib import Path

import cv2
import numpy as np

ROOT = Path(r"D:\GenshinElementLed")
DATA = ROOT / "data"
TMP = ROOT / "tmp"

chars = json.loads((DATA / "characters.json").read_text(encoding="utf-8"))["characters"]
by_icon = {c["icon"]: c for c in chars}


def load_rgba(icon):
    p = DATA / "avatars" / f"{icon}.png"
    img = cv2.imread(str(p), cv2.IMREAD_UNCHANGED)
    return img  # BGRA


def locate_avatar(frame, icon, sizes=range(44, 76, 2), roi=None):
    """用带 alpha mask 的模板匹配在区域中找头像，返回 (score, cx, cy, size)"""
    im = frame if roi is None else frame[roi[1]:roi[3], roi[0]:roi[2]]
    ox, oy = (0, 0) if roi is None else (roi[0], roi[1])
    tmpl_full = load_rgba(icon)
    best = (-1, 0, 0, 0)
    for s in sizes:
        tmpl = cv2.resize(tmpl_full, (s, s), interpolation=cv2.INTER_AREA)
        bgr = tmpl[:, :, :3].astype(np.float32)
        alpha = (tmpl[:, :, 3] > 128).astype(np.uint8) * 255
        # matchTemplate 支持 mask（TM_CCORR_NORMED / TM_SQDIFF）
        res = cv2.matchTemplate(im, tmpl[:, :, :3], cv2.TM_CCORR_NORMED, mask=alpha)
        _, mx, _, loc = cv2.minMaxLoc(res)
        if mx > best[0]:
            best = (mx, ox + loc[0] + s / 2, oy + loc[1] + s / 2, s)
    return best


def classify(frame, cx, cy, box, templates):
    """裁剪方形区域，与全部模板做 masked NCC，返回排序列表"""
    half = box / 2
    x0, y0 = int(round(cx - half)), int(round(cy - half))
    crop = frame[y0:y0 + box, x0:x0 + box]
    if crop.shape[0] != box or crop.shape[1] != box:
        return []
    N = 48
    crop_s = cv2.resize(crop, (N, N), interpolation=cv2.INTER_AREA).astype(np.float32)
    out = []
    for c in chars:
        tpl = templates.get(c["icon"])
        if tpl is None:
            continue
        rgb, mask = tpl
        a = crop_s[mask]
        b = rgb[mask]
        a0 = a - a.mean()
        b0 = b - b.mean()
        denom = (np.linalg.norm(a0) * np.linalg.norm(b0)) + 1e-6
        score = float((a0 * b0).sum() / denom)
        out.append((score, c["name"], c["element"]))
    out.sort(reverse=True)
    return out


# 预渲染模板（48x48，alpha>200 的内部区域作为 mask）
templates = {}
for c in chars:
    img = load_rgba(c["icon"])
    s = cv2.resize(img, (48, 48), interpolation=cv2.INTER_AREA)
    bgr = cv2.cvtColor(s[:, :, :3], cv2.COLOR_BGR2RGB).astype(np.float32)
    # 稍微腐蚀 alpha，去掉边缘混色像素
    a = (s[:, :, 3] > 235).astype(np.uint8)
    a = cv2.erode(a, np.ones((3, 3), np.uint8), iterations=1).astype(bool)
    templates[c["icon"]] = (bgr, a)

for shot, expect in [("hud_gf2.jpg", ["UI_AvatarIcon_Side_Fischl", "UI_AvatarIcon_Side_Barbara", "UI_AvatarIcon_Side_Amber", "UI_AvatarIcon_Side_Noelle"]),
                     ("hud_gf.jpg", ["UI_AvatarIcon_Side_Fischl", None, "UI_AvatarIcon_Side_Amber", "UI_AvatarIcon_Side_Noelle"])]:
    frame = cv2.imread(str(TMP / shot))
    H, W = frame.shape[:2]
    print("=" * 70)
    print(shot, W, H)
    # ROI: 右侧队伍栏
    roi = (int(W * 0.76), int(H * 0.24), W, int(H * 0.68))
    # 1) 几何：用每个期望角色的侧脸头像定位
    for i, icon in enumerate(expect):
        if icon is None:
            continue
        sc, cx, cy, size = locate_avatar(frame, icon, roi=roi)
        print(f"  slot{i+1} expect={icon:<34} locate: ncc={sc:.3f} center=({cx:.1f},{cy:.1f}) size={size}  norm=({cx/W:.4f},{cy/H:.4f}) size/H={size/H:.4f}")

    # 2) 假设几何：根据 hud_gf2 得到的行中心先粗算（待下面填）
    #    用模板定位到的 Fischl 行做基准：行间距 ~88.7px
    c0 = "UI_AvatarIcon_Side_Fischl"
    _, fx, fy, fsize = locate_avatar(frame, c0, roi=roi)
    row_y = [fy + 88.8 * i for i in range(4)]
    print("  rows y:", [round(y, 1) for y in row_y])
    # 3) 每个位置分类
    for i, cy in enumerate(row_y):
        res = classify(frame, fx, cy, 56, templates)
        top = ", ".join(f"{n}({e}) {s:.3f}" for s, n, e in res[:3])
        print(f"  slot{i+1} classify@({fx:.0f},{cy:.0f}): {top}")

    # 4) 名字区域白度统计（找到名字栏）
    for i, cy in enumerate(row_y):
        # 名字列 x: 从 W*0.845 到 W*0.915, y: cy-22 .. cy+12
        x0, x1 = int(W * 0.845), int(W * 0.915)
        y0, y1 = int(cy - 24), int(cy + 14)
        patch = frame[y0:y1, x0:x1].astype(np.int16)
        mn = patch.min(axis=2)  # min(B,G,R) 接近亮度
        mx = patch.max(axis=2)
        white = (mn > 195) & ((mx - mn) < 45)
        cnt = int(white.sum())
        print(f"  slot{i+1} name-white px={cnt:5d}  p99(minch)={int(np.percentile(mn, 99)):3d}")