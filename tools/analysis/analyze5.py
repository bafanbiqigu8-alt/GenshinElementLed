# -*- coding: utf-8 -*-
"""临时分析脚本 5：向量化多尺度/多位移模板搜索原型。"""
import json, time
from pathlib import Path
import cv2, numpy as np

ROOT = Path(r"D:\GenshinElementLed")
DATA = ROOT / "data"
TMP = ROOT / "tmp"
chars = json.loads((DATA / "characters.json").read_text(encoding="utf-8"))["characters"]
chars = [c for c in chars if "PlayerBoy" not in c["icon"] and "PlayerGirl" not in c["icon"]]

N = 40


def build_bank(S):
    Tw_list, W_list, norm_list, meta = [], [], [], []
    for c in chars:
        img = cv2.imread(str(DATA / c["file"]), cv2.IMREAD_UNCHANGED)
        img = cv2.resize(img, (S, S), interpolation=cv2.INTER_AREA)
        ys, xs = np.where(img[:, :, 3] > 40)
        cx, cy = (xs.min() + xs.max()) // 2, (ys.min() + ys.max()) // 2
        pad = S
        big = cv2.copyMakeBorder(img, pad, pad, pad, pad, cv2.BORDER_CONSTANT, value=(0, 0, 0, 0))
        can = big[pad + cy - S // 2: pad + cy + S // 2, pad + cx - S // 2: pad + cx + S // 2]
        rgb = cv2.cvtColor(cv2.resize(can[:, :, :3], (N, N), interpolation=cv2.INTER_AREA), cv2.COLOR_BGR2RGB).astype(np.float32)
        a = (cv2.resize(can[:, :, 3], (N, N), interpolation=cv2.INTER_AREA) > 235).astype(np.uint8)
        a = cv2.erode(a, np.ones((3, 3), np.uint8), 1).astype(np.float32)
        w = a.reshape(-1)
        sw = w.sum()
        v = rgb.reshape(-1, 3)
        mean = (v * w[:, None]).sum(0) / sw
        t = ((v - mean) * w[:, None]).reshape(-1)
        Tw_list.append(t)
        W_list.append(w)
        norm_list.append(np.linalg.norm(t) + 1e-6)
        meta.append((c["name"], c["element"]))
    return (np.stack(Tw_list), np.stack(W_list), np.array(norm_list), meta)


def search(frame, row_y, H, W):
    scales = [0.0800, 0.0852, 0.0900]
    dxs = [-8, -4, 0, 4]
    dys = [-24, -20, -16, -12, -8, -4, 0, 4]
    t0 = time.perf_counter()
    best = {}  # (name, element) -> (score, scale, dx, dy)
    for sf in scales:
        S = int(round(sf * H))
        Tw, Wt, normt, meta = build_bank(S)
        crops, geoms = [], []
        for dx in dxs:
            for dy in dys:
                cx = int(round(W - 0.117 * H + dx)); cy = int(round(row_y + dy))
                x0, y0 = cx - S // 2, cy - S // 2
                if x0 < 0 or y0 < 0 or x0 + S > W or y0 + S > H:
                    continue
                crop = frame[y0:y0 + S, x0:x0 + S]
                csmall = cv2.cvtColor(cv2.resize(crop, (N, N), interpolation=cv2.INTER_AREA), cv2.COLOR_BGR2RGB).astype(np.float32).reshape(-1)
                crops.append(csmall)
                geoms.append((sf, dx, dy))
        C = np.stack(crops)                      # (K, P*3)
        K = C.shape[0]
        P = N * N
        dots = C @ Tw.T                          # (K, M)
        Cde = C.reshape(K, P, 3).transpose(0, 2, 1).reshape(K * 3, P)
        C2de = Cde * Cde
        cw = (Cde @ Wt.T).reshape(K, 3, -1)       # (K,3,M)
        c2w = (C2de @ Wt.T).reshape(K, 3, -1)
        sw = Wt.sum(1)[None, None, :]
        energy = np.maximum((c2w - cw * cw / sw).sum(1), 1e-6)   # (K,M)
        scores = dots / (np.sqrt(energy) * normt[None, :])   # (K, M)
        # 每个模板/几何组合里，记录全局 top
        flat_idx = np.argsort(scores.ravel())[::-1][:15]
        for fi in flat_idx:
            k, m = divmod(int(fi), scores.shape[1])
            sc = float(scores[k, m]); sf_, dx_, dy_ = geoms[k]
            name, elem = meta[m]
            key = (name, elem)
            if key not in best or sc > best[key][0]:
                best[key] = (sc, sf_, dx_, dy_)
    top = sorted([(v[0], k[0], k[1], v[1], v[2], v[3]) for k, v in best.items()], reverse=True)[:5]
    return top, (time.perf_counter() - t0) * 1000


for shot, active_idx in [("hud_gf2.jpg", 0), ("hud_gf.jpg", 0), ("hud_pb.jpg", 1)]:
    frame = cv2.imread(str(TMP / shot))
    H, W = frame.shape[:2]
    row_y = 0.3306 * H + 0.0847 * H * active_idx
    top, ms = search(frame, row_y, H, W)
    print("=" * 78)
    print(f"{shot} active_row={active_idx+1} row_y={row_y:.1f}  search_time={ms:.0f}ms")
    for sc, name, elem, sf, dx, dy in top:
        print(f"   {name:<6} {elem:<8} score={sc:.3f} scale={sf} dx={dx} dy={dy}")