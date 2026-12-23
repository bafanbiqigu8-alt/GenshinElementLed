# -*- coding: utf-8 -*-
"""临时分析脚本 6：两阶段搜索（粗搜 N=40 → 精修 full-res cv2）验证。"""
import json, time
from pathlib import Path
import cv2, numpy as np

ROOT = Path(r"D:\GenshinElementLed")
DATA = ROOT / "data"
TMP = ROOT / "tmp"
chars = json.loads((DATA / "characters.json").read_text(encoding="utf-8"))["characters"]
chars = [c for c in chars if "PlayerBoy" not in c["icon"] and "PlayerGirl" not in c["icon"]]
N = 32
_icon_cache = {}


def load_icon(file):
    if file not in _icon_cache:
        _icon_cache[file] = cv2.imread(str(DATA / file), cv2.IMREAD_UNCHANGED)
    return _icon_cache[file]


def canvas_for(c, S):
    img = cv2.resize(load_icon(c["file"]), (S, S), interpolation=cv2.INTER_AREA)
    ys, xs = np.where(img[:, :, 3] > 40)
    cx, cy = (xs.min() + xs.max()) // 2, (ys.min() + ys.max()) // 2
    pad = S
    big = cv2.copyMakeBorder(img, pad, pad, pad, pad, cv2.BORDER_CONSTANT, value=(0, 0, 0, 0))
    return big[pad + cy - S // 2: pad + cy + S // 2, pad + cx - S // 2: pad + cx + S // 2]


def build_bank(S):
    Tw, Wt, normt, meta = [], [], [], []
    for c in chars:
        can = canvas_for(c, S)
        rgb = cv2.cvtColor(cv2.resize(can[:, :, :3], (N, N), interpolation=cv2.INTER_AREA), cv2.COLOR_BGR2RGB).astype(np.float32)
        a = (cv2.resize(can[:, :, 3], (N, N), interpolation=cv2.INTER_AREA) > 235).astype(np.uint8)
        a = cv2.erode(a, np.ones((3, 3), np.uint8), 1).astype(np.float32)
        w = a.reshape(-1)
        sw = w.sum()
        v = rgb.reshape(-1, 3)
        mean = (v * w[:, None]).sum(0) / sw
        t = ((v - mean) * w[:, None]).reshape(-1)
        Tw.append(t); Wt.append(w); normt.append(np.linalg.norm(t) + 1e-6); meta.append(c)
    return np.stack(Tw), np.stack(Wt), np.array(normt), meta


def coarse_search(frame, row_y, H, W, topk=6):
    scales = [0.0790, 0.0852, 0.0910]
    dxs = list(range(-8, 9, 2))
    dys = list(range(-24, 7, 2))
    cand = {}
    for sf in scales:
        S = int(round(sf * H)); P = N * N
        Tw, Wt, normt, meta = build_bank(S)
        crops, geoms = [], []
        for dx in dxs:
            for dy in dys:
                cx = int(round(W - 0.117 * H + dx)); cy = int(round(row_y + dy))
                x0, y0 = cx - S // 2, cy - S // 2
                if x0 < 0 or y0 < 0 or x0 + S > W or y0 + S > H: continue
                crop = frame[y0:y0 + S, x0:x0 + S]
                cs = cv2.cvtColor(cv2.resize(crop, (N, N), interpolation=cv2.INTER_AREA), cv2.COLOR_BGR2RGB).astype(np.float32).reshape(-1)
                crops.append(cs); geoms.append((sf, cx, cy))
        C = np.stack(crops); K = C.shape[0]
        dots = C @ Tw.T
        Cde = C.reshape(K, P, 3).transpose(0, 2, 1).reshape(K * 3, P)
        cw = (Cde @ Wt.T).reshape(K, 3, -1)
        c2w = ((Cde * Cde) @ Wt.T).reshape(K, 3, -1)
        sw = Wt.sum(1)[None, None, :]
        energy = np.maximum((c2w - cw * cw / sw).sum(1), 1e-6)
        scores = dots / (np.sqrt(energy) * normt[None, :])
        k = scores.max(axis=0)  # per template best
        idx = np.unravel_index(scores.argmax(axis=0), scores.shape)
        for m in range(len(meta)):
            sc = float(scores[idx[0][m], m]); sf_, cx_, cy_ = geoms[idx[0][m]]
            key = meta[m]["icon"]
            if key not in cand or sc > cand[key][0]:
                cand[key] = (sc, meta[m], sf_, cx_, cy_)
    return sorted(cand.values(), key=lambda t: -t[0])[:topk]


def refine(frame, cand_list, H, W):
    out = []
    for sc0, c, sf, cx, cy in cand_list:
        best = (-1, sf, cx, cy)
        for dS in (-4, 0, 4, 8):
            S = int(round(sf * H)) + dS
            can = canvas_for(c, S)
            alpha = (can[:, :, 3] > 128).astype(np.uint8) * 255
            m = 12
            x0 = cx - S // 2 - m; y0 = cy - S // 2 - m
            if x0 < 0 or y0 < 0 or x0 + S + 2 * m > W or y0 + S + 2 * m > H: continue
            win = frame[y0:y0 + S + 2 * m, x0:x0 + S + 2 * m]
            res = cv2.matchTemplate(win, can[:, :, :3], cv2.TM_CCOEFF_NORMED, mask=alpha)
            _, mx, _, loc = cv2.minMaxLoc(res)
            if mx > best[0]:
                best = (float(mx), S / H, x0 + loc[0] + S // 2, y0 + loc[1] + S // 2)
        out.append((best[0], c["name"], c["element"], best[1], best[2], best[3]))
    out.sort(reverse=True)
    return out


for shot, active_idx in [("hud_gf2.jpg", 0), ("hud_gf.jpg", 0), ("hud_pb.jpg", 1)]:
    frame = cv2.imread(str(TMP / shot)); H, W = frame.shape[:2]
    row_y = 0.3306 * H + 0.0847 * H * active_idx
    t0 = time.perf_counter()
    coarse = coarse_search(frame, row_y, H, W, topk=6)
    t1 = time.perf_counter()
    ref = refine(frame, coarse, H, W)
    t2 = time.perf_counter()
    print("=" * 78)
    print(f"{shot}: coarse {1000*(t1-t0):.0f}ms  refine {1000*(t2-t1):.0f}ms")
    print("  coarse:", ", ".join(f"{c['name']}{c['element']} {s:.2f}" for s, c, sf, cx, cy in coarse[:4]))
    for sc, name, elem, sf, x, y in ref[:5]:
        print(f"   {name:<6} {elem:<8} refined={sc:.3f} scale={sf:.4f} center=({x},{y})")