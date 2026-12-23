# -*- coding: utf-8 -*-
"""屏幕识别：从原神 HUD 右侧队伍栏判断当前场上角色与元素。

支持两套 HUD 布局（游戏会随最后使用的输入设备在「键鼠界面」和「手柄界面」间自动切换）：
  - kbm（键鼠）：4 行，行距 0.0847H，头像中心距右缘 0.117H，在场头像画布 0.0852H；
                 后台角色有实心白编号牌，在场角色编号牌变暗；场上名字亮白。
  - pad（手柄）：4 行，行距 0.0710H，头像中心距右缘约 0.181H，在场头像画布 0.0708H；
                 在场行背后有一条半透明白色高亮横幅（名字亮白），后台名字变灰、无编号牌，
                 右侧是十字键图标。

活跃行判定：
  - kbm：score = 名字白像素 - 2 × 编号牌白像素（编号牌本身也是「处于键鼠界面」的证据）。
  - pad：横幅亮度差 = 行中心带平均亮度 - 上下参考带（行间隙）平均亮度；最高且过阈值者为在场行。

头像匹配（两套布局共用）：
  1) 粗搜：32x32 缩略图，3 个尺寸 × 若干像素偏移，全部角色一次矩阵乘法算完；
  2) 精修：粗搜前 6 名，原分辨率 cv2.matchTemplate + alpha 蒙版；
  3) 最高分 >= min_score 才采信，否则返回 unknown（上层会先保持原颜色再变灰白）。
  4) 稳态（连续帧）只用上一帧命中的模板做小窗口校验，约 4~7ms；切人/切布局才完整搜索。
"""
from __future__ import annotations

import json
import logging
from dataclasses import dataclass, field
from pathlib import Path

import cv2
import numpy as np

log = logging.getLogger(__name__)

ROOT = Path(__file__).resolve().parent.parent
DATA_DIR = ROOT / "data"
CHAR_FILE = DATA_DIR / "characters.json"

# ---------- 1080p 基准的 HUD 几何参数（均按画面高度 H 归一化） ----------
ROW_COUNT = 4
AVATAR_X_K = 0.117                   # kbm：头像中心 x = W - AVATAR_X_K * H
NAME_BOX = (-0.245, -0.155, -0.026, 0.012)   # (x0,x1 距右边缘, y0,y1 相对行中心) / H
BADGE_BOX = (-0.0444, 0.014, 0.013)          # 编号牌：(中心距右边缘, 半宽, 半高) / H

LAYOUTS = {
    # 键鼠界面（旧标定，已在新版客户端 2560x1440 上实测 0.966~0.992）
    "kbm": {
        "row_y0": 0.3306, "row_dy": 0.0847,
        "avatar_x": 0.117,
        "scales": (0.0790, 0.0852, 0.0910),
        "dx": tuple(range(-12, 13, 2)),      # 1080p 像素偏移
        "dy": tuple(range(-24, 7, 2)),
    },
    # 手柄界面（实测 2560x1440 两帧：活跃头像 S=100~102, cx=2285~2311, cy=577）
    "pad": {
        "row_y0": 0.3313, "row_dy": 0.0710,
        "avatar_x": 0.181,
        "scales": (0.0656, 0.0708, 0.0756),
        "dx": tuple(range(-14, 17, 2)),      # 覆盖队伍栏滑动动画造成的水平位移
        "dy": tuple(range(-18, 9, 2)),
    },
}
LAYOUT_CN = {"kbm": "键鼠界面", "pad": "手柄界面"}

# kbm 活跃行判定（1080p 归一化后的白像素数）
ACTIVE_MIN_SCORE = 100.0
ACTIVE_MIN_MARGIN = 40.0
BADGE_EVIDENCE = 60.0                # 编号牌白像素超过它 → 判定为键鼠界面
# 键鼠界面队伍栏也会随版本/场景上下移动（实测 2560x1440 可相差约 50~70px），
# 对首行 y0 做相位扫描，用「3 个亮编号牌 + 1 个被压暗的在场编号牌」锁定真实行网格。
KBM_Y0_SCAN = (0.140, 0.400, 0.004)  # (起点, 终点, 步长) /H
KBM_STRONG_BADGE = 200.0
KBM_ACTIVE_BADGE_MAX = 80.0

# pad 活跃行判定：检测名字右侧的白色 ◀ 三角箭头（实心左三角，约 9×13px @1440p）。
# 相比亮度横幅，它不受亮背景（白墙/楼梯/天空）干扰，同时直接给出在场行 y。
PAD_ARROW_X = (-0.255, -0.175)       # 箭头搜索横向范围（W + x*H）
PAD_ARROW_Y = (0.22, 0.57)           # 纵向范围 /H（覆盖整列队伍栏）
PAD_ARROW_THRESHOLD = 0.78
PAD_ARROW_ROW_OFFSET = 0.0052        # 箭头中心比行中心略低 /H
PAD_Y0_SCAN = (0.265, 0.004)         # 兼容保留（旧横幅相位扫描起点）
PAD_NAME_MIN = 100.0                 # 兼容保留

# 头像搜索（偏移均为 1080p 像素，按 H/1080 缩放）
COARSE_N = 32                         # 粗搜缩略图边长
COARSE_TOPK = 6
REFINE_DS = (-4, 0, 4, 8)             # 精修时模板尺寸微调（像素）
REFINE_MARGIN = 12                    # 精修窗口外扩（像素）
VERIFY_TOLERANCE = 0.03               # 稳态校验阈值 = min_score - 该值

ELEMENT_CN = {
    "pyro": "火", "hydro": "水", "anemo": "风", "electro": "雷",
    "dendro": "草", "cryo": "冰", "geo": "岩",
}


@dataclass
class Detection:
    element: str | None = None
    name: str | None = None
    score: float = 0.0
    row: int | None = None
    active_row: int | None = None
    rows: list[dict] = field(default_factory=list)
    box: tuple[int, int, int, int] | None = None   # 匹配到的头像框 (x0,y0,x1,y1)
    layout: str | None = None                      # "kbm" / "pad" / None
    row_index: int | None = None                   # 在场行在 det.rows 里的下标（调试标注用）

    @property
    def element_cn(self) -> str:
        return ELEMENT_CN.get(self.element or "", "")


class ElementDetector:
    def __init__(self, data_dir: Path | str = DATA_DIR, min_score: float = 0.80) -> None:
        self.data_dir = Path(data_dir)
        self.min_score = float(min_score)
        raw = json.loads((self.data_dir / "characters.json").read_text(encoding="utf-8"))
        # 排除旅行者：空/荧 7 种元素共用同一张侧脸头像，无法靠头像区分元素
        self.chars = [c for c in raw["characters"]
                      if "PlayerBoy" not in c["icon"] and "PlayerGirl" not in c["icon"]]
        self._by_icon = {c["icon"]: c for c in self.chars}
        self._icons: dict[str, np.ndarray] = {}
        self._canvases: dict[tuple[str, int], np.ndarray] = {}
        self._verify_cache: dict[tuple[str, int], tuple[np.ndarray, np.ndarray]] = {}
        self._banks: dict[int, tuple] = {}
        self._arrow_kernels: dict[int, np.ndarray] = {}
        self._verified: dict | None = None
        self.last_ranking: list[dict] = []

    # ---------- 模板 ----------
    def _load_icon(self, icon: str) -> np.ndarray:
        img = self._icons.get(icon)
        if img is None:
            c = self._by_icon[icon]
            img = cv2.imread(str(self.data_dir / c["file"]), cv2.IMREAD_UNCHANGED)
            if img is None:
                raise FileNotFoundError(c["file"])
            self._icons[icon] = img
        return img

    def _canvas(self, icon: str, S: int) -> np.ndarray:
        """把 128x128 头像缩放到 S，并按 alpha 包围盒中心裁成居中 SxS 画布（越界补透明）。"""
        key = (icon, S)
        can = self._canvases.get(key)
        if can is None:
            img = cv2.resize(self._load_icon(icon), (S, S), interpolation=cv2.INTER_AREA)
            ys, xs = np.where(img[:, :, 3] > 40)
            cx, cy = (int(xs.min()) + int(xs.max())) // 2, (int(ys.min()) + int(ys.max())) // 2
            pad = S
            big = cv2.copyMakeBorder(img, pad, pad, pad, pad, cv2.BORDER_CONSTANT, value=(0, 0, 0, 0))
            can = big[pad + cy - S // 2: pad + cy + S // 2, pad + cx - S // 2: pad + cx + S // 2].copy()
            if len(self._canvases) > 400:  # 防止极端情况下无限增长
                self._canvases.clear()
            self._canvases[key] = can
        return can

    def _verify_canvas(self, icon: str, S: int) -> tuple[np.ndarray, np.ndarray]:
        key = (icon, S)
        got = self._verify_cache.get(key)
        if got is None:
            can = self._canvas(icon, S)
            bgr = np.ascontiguousarray(can[:, :, :3])
            alpha = (can[:, :, 3] > 128).astype(np.uint8) * 255
            got = (bgr, alpha)
            self._verify_cache[key] = got
        return got

    def _bank(self, S: int):
        """粗搜模板库：N=32 的归一化颜色向量 Tw、掩码 Wt、范数 normt。按 S 缓存。"""
        bank = self._banks.get(S)
        if bank is not None:
            return bank
        N = COARSE_N
        Tw, Wt, normt, meta = [], [], [], []
        for c in self.chars:
            can = self._canvas(c["icon"], S)
            rgb = cv2.cvtColor(cv2.resize(can[:, :, :3], (N, N), interpolation=cv2.INTER_AREA),
                               cv2.COLOR_BGR2RGB).astype(np.float32)
            a = (cv2.resize(can[:, :, 3], (N, N), interpolation=cv2.INTER_AREA) > 235).astype(np.uint8)
            a = cv2.erode(a, np.ones((3, 3), np.uint8), 1).astype(np.float32)
            w = a.reshape(-1)
            sw = float(w.sum())
            if sw < 30:
                continue
            v = rgb.reshape(-1, 3)
            mean = (v * w[:, None]).sum(0) / sw
            t = ((v - mean) * w[:, None]).reshape(-1)
            Tw.append(t)
            Wt.append(w)
            normt.append(float(np.linalg.norm(t)) + 1e-6)
            meta.append(c)
        bank = (np.stack(Tw), np.stack(Wt), np.array(normt), meta)
        self._banks[S] = bank
        return bank

    # ---------- 活跃行 ----------
    @staticmethod
    def _band_lum(frame: np.ndarray, H: int, W: int, x0: float, x1: float, y0: float, y1: float) -> float:
        xa, xb = max(0, int(round(x0))), min(W, int(round(x1)))
        ya, yb = max(0, int(round(y0))), min(H, int(round(y1)))
        if xb <= xa or yb <= ya:
            return 0.0
        b, g, r = cv2.mean(frame[ya:yb, xa:xb])[:3]
        return 0.114 * b + 0.587 * g + 0.299 * r

    def _row_metrics(self, frame: np.ndarray, H: int, W: int, layout: str, y0_px: float | None = None) -> list[dict]:
        lay = LAYOUTS[layout]
        norm = (H / 1080.0) ** 2
        y0 = lay["row_y0"] * H if y0_px is None else float(y0_px)
        dy_px = lay["row_dy"] * H
        rows = []
        for i in range(ROW_COUNT):
            y = y0 + dy_px * i
            # 名字区白像素（kbm 用；pad 仅记录）
            nx0, nx1 = int(round(W + NAME_BOX[0] * H)), int(round(W + NAME_BOX[1] * H))
            ny0, ny1 = int(round(y + NAME_BOX[2] * H)), int(round(y + NAME_BOX[3] * H))
            p = frame[max(0, ny0):max(0, ny1), max(0, nx0):min(W, nx1)].astype(np.int16)
            if p.size:
                mn = p.min(axis=2); mx = p.max(axis=2)
                nw = int(((mn > 190) & ((mx - mn) < 45)).sum())
            else:
                nw = 0
            # 编号牌白像素（kbm 用；pad 模式下十字键图标不在该框内，恒为 0）
            bcx = W + BADGE_BOX[0] * H
            bh, bv = BADGE_BOX[1] * H, BADGE_BOX[2] * H
            bx0_, bx1_ = int(round(bcx - bh)), int(round(bcx + bh))
            by0, by1 = int(round(y - bv)), int(round(y + bv))
            bp = frame[max(0, by0):max(0, by1), max(0, bx0_):min(W, bx1_)].astype(np.int16)
            if bp.size:
                bmn = bp.min(axis=2); bmx = bp.max(axis=2)
                bw = int(((bmn > 190) & ((bmx - bmn) < 40)).sum())
            else:
                bw = 0
            row = {
                "y": y,
                "name_white": nw / norm,
                "badge_white": bw / norm,
                "banner_diff": 0.0,
                "active_score": 0.0,
            }
            rows.append(row)
        return rows

    def _pick_active(self, rows: list[dict], layout: str) -> int | None:
        if layout == "pad":
            best, second, bs, ss = -1, -1, -1e9, -1e9
            for i, r in enumerate(rows):
                s = r["banner_diff"]
                r["active_score"] = s
                if s > bs:
                    second, ss = best, bs
                    best, bs = i, s
                elif s > ss:
                    second, ss = i, s
            if best >= 0 and bs >= PAD_MIN_SCORE and bs - ss >= PAD_MIN_MARGIN:
                return best
            return None

        # kbm：名字白像素 - 2 * 编号牌白像素
        best, second, best_score, second_score = None, -1, -1e9, -1e9
        for i, r in enumerate(rows):
            s = r["name_white"] - 2.0 * r["badge_white"]
            r["active_score"] = s
            if s > best_score:
                second, second_score = best, best_score
                best, best_score = i, s
            elif s > second_score:
                second, second_score = i, s
        if best is not None and best_score >= ACTIVE_MIN_SCORE and best_score - second_score >= ACTIVE_MIN_MARGIN:
            return best
        return None

    def _eval_kbm(self, frame: np.ndarray, H: int, W: int):
        """键鼠界面：对首行 y0 做相位扫描。

        键鼠队伍栏有 3 个亮白编号牌 + 1 个被压暗的在场编号牌（白像素近 0）。
        以「强编号牌行数最多、且在场行编号牌必须暗」筛选真实行网格，再按
        `name_white - 2*badge_white` 选在场行，兼容队伍栏整体上移/下移。
        """
        lay = LAYOUTS["kbm"]
        start, end, step_f = KBM_Y0_SCAN
        start_px, end_px, step_px = start * H, end * H, max(1.0, step_f * H)
        best_key = None
        best_rows = None
        best_active = None
        n = int((end_px - start_px) / step_px)
        for k in range(n + 1):
            y0 = start_px + k * step_px
            rows = self._row_metrics(frame, H, W, "kbm", y0_px=y0)
            active = self._pick_active(rows, "kbm")
            if active is None:
                continue
            strong_idx = [i for i, r in enumerate(rows) if r["badge_white"] >= KBM_STRONG_BADGE]
            low_idx = [i for i, r in enumerate(rows) if r["badge_white"] < KBM_ACTIVE_BADGE_MAX]
            if len(strong_idx) != 3 or len(low_idx) != 1:
                continue
            if active != low_idx[0]:
                continue
            sv = [rows[i]["badge_white"] for i in strong_idx]
            if max(sv) > 2.0 * min(sv):
                continue
            key = (len(strong_idx), rows[active]["active_score"])
            if best_key is None or key > best_key:
                best_key, best_rows, best_active = key, rows, active
        if best_rows is None:
            return self._row_metrics(frame, H, W, "kbm"), None
        return best_rows, best_active

    def _arrow_kernel(self, H: int) -> np.ndarray:
        """实心左指三角（◀）匹配核：三角内 +1/Nin，框内其余 -1/Nout。

        对纯白背景（内外都白）得分≈0，对白色三角（内白外非白）得分≈1。
        """
        K = self._arrow_kernels.get(H)
        if K is not None:
            return K
        s = H / 1440.0
        h = max(7, int(round(13 * s)) | 1)
        w = max(5, int(round(9 * s)) | 1)
        pad = max(2, int(round(3 * s)))
        inner = np.zeros((h + 2 * pad, w + 2 * pad), np.float32)
        maxd = (h - 1) / 2.0
        for i in range(h):
            d = abs(i - maxd)
            xl = int(round((w - 1) * d / maxd)) if maxd > 0 else 0
            inner[pad + i, pad + xl:pad + w] = 1.0
        nin = float(inner.sum())
        K = np.zeros_like(inner)
        K[inner > 0] = 1.0 / nin
        K[inner == 0] = -1.0 / (inner.size - nin)
        self._arrow_kernels[H] = K
        return K

    def _find_pad_arrow(self, frame: np.ndarray, H: int, W: int):
        """在手柄界面队伍栏区域找白色 ◀ 箭头，返回 (score, cx, cy)。"""
        K = self._arrow_kernel(H)
        mn = frame.min(axis=2).astype(np.int16)
        mx = frame.max(axis=2).astype(np.int16)
        mask = ((mn > 185) & ((mx - mn) < 55)).astype(np.float32)
        xa = max(0, int(round(W + PAD_ARROW_X[0] * H)))
        xb = min(W, int(round(W + PAD_ARROW_X[1] * H)))
        ya = max(0, int(round(PAD_ARROW_Y[0] * H)))
        yb = min(H, int(round(PAD_ARROW_Y[1] * H)))
        if xb <= xa or yb <= ya:
            return -1.0, 0, 0
        roi = mask[ya:yb, xa:xb]
        r = cv2.filter2D(roi, -1, K, borderType=cv2.BORDER_CONSTANT)
        _, mxv, _, ml = cv2.minMaxLoc(r)
        return float(mxv), xa + ml[0], ya + ml[1]

    def _eval_pad(self, frame: np.ndarray, H: int, W: int):
        """手柄界面：用在场行名字右侧的白色 ◀ 箭头定位活跃行。

        箭头模板不受亮背景干扰，且其 y 直接给出活跃行中心；
        再按行距回推 4 行网格（槽位只用于显示/日志）。
        """
        score, _cx, cy = self._find_pad_arrow(frame, H, W)
        if score < PAD_ARROW_THRESHOLD:
            return self._row_metrics(frame, H, W, "pad"), None
        active_y = float(cy) - PAD_ARROW_ROW_OFFSET * H
        dy = LAYOUTS["pad"]["row_dy"] * H
        start = PAD_Y0_SCAN[0] * H
        import math
        q = int(math.floor((active_y - start) / dy))
        active = max(0, min(ROW_COUNT - 1, q))
        y0 = active_y - active * dy
        rows = self._row_metrics(frame, H, W, "pad", y0_px=y0)
        rows[active]["active_score"] = score * 100.0
        return rows, active

    def _select_layout(self, frame: np.ndarray, H: int, W: int):
        """返回 (layout, rows, active_row)。按证据选择键鼠/手柄布局。"""
        rows_kb, active_kb = self._eval_kbm(frame, H, W)
        if active_kb is not None:
            return "kbm", rows_kb, active_kb
        rows_pd, active_pd = self._eval_pad(frame, H, W)
        if active_pd is not None:
            return "pad", rows_pd, active_pd
        # 加载画面 / 菜单 / 过场 / 识别不清：交由上层保持上一个颜色
        return None, rows_kb, None

    # ---------- 匹配 ----------
    def _coarse(self, frame: np.ndarray, row_y: float, H: int, W: int, layout: str) -> list[dict]:
        lay = LAYOUTS[layout]
        k = H / 1080.0
        best: dict[str, tuple] = {}
        for sf in lay["scales"]:
            S = int(round(sf * H))
            if S < 40:
                continue
            Tw, Wt, normt, meta = self._bank(S)
            N = COARSE_N
            P = N * N
            crops, geoms = [], []
            for dx in lay["dx"]:
                for dy in lay["dy"]:
                    cx = int(round(W - lay["avatar_x"] * H + dx * k))
                    cy = int(round(row_y + dy * k))
                    x0, y0 = cx - S // 2, cy - S // 2
                    if x0 < 0 or y0 < 0 or x0 + S > W or y0 + S > H:
                        continue
                    crop = frame[y0:y0 + S, x0:x0 + S]
                    cs = cv2.cvtColor(cv2.resize(crop, (N, N), interpolation=cv2.INTER_AREA),
                                      cv2.COLOR_BGR2RGB).astype(np.float32).reshape(-1)
                    crops.append(cs)
                    geoms.append((sf, cx, cy))
            if not crops:
                continue
            C = np.stack(crops)
            K = C.shape[0]
            dots = C @ Tw.T
            Cde = C.reshape(K, P, 3).transpose(0, 2, 1).reshape(K * 3, P)
            cw = (Cde @ Wt.T).reshape(K, 3, -1)
            c2w = ((Cde * Cde) @ Wt.T).reshape(K, 3, -1)
            sw = Wt.sum(1)[None, None, :]
            energy = np.maximum((c2w - cw * cw / sw).sum(1), 1e-6)
            scores = dots / (np.sqrt(energy) * normt[None, :])   # (K, M)
            for m, c in enumerate(meta):
                ki = int(np.argmax(scores[:, m]))
                sc = float(scores[ki, m])
                prev = best.get(c["icon"])
                if prev is None or sc > prev[0]:
                    sf_, cx_, cy_ = geoms[ki]
                    best[c["icon"]] = (sc, c, sf_, cx_, cy_)
        out = sorted(best.values(), key=lambda t: -t[0])[:COARSE_TOPK]
        return [{"score": s, "char": c, "sf": sf, "cx": cx, "cy": cy} for s, c, sf, cx, cy in out]

    def _refine(self, frame: np.ndarray, cands: list[dict], H: int, W: int) -> list[dict]:
        k = H / 1080.0
        margin = max(6, int(round(REFINE_MARGIN * k)))
        out: list[dict] = []
        for cand in cands:
            c = cand["char"]
            S0 = int(round(cand["sf"] * H))
            best = None
            for dS in REFINE_DS:
                S = S0 + int(round(dS * k))
                if S < 40 or S >= min(H, W):
                    continue
                can = self._canvas(c["icon"], S)
                alpha = (can[:, :, 3] > 128).astype(np.uint8) * 255
                x0 = cand["cx"] - S // 2 - margin
                y0 = cand["cy"] - S // 2 - margin
                if x0 < 0 or y0 < 0 or x0 + S + 2 * margin > W or y0 + S + 2 * margin > H:
                    continue
                win = frame[y0:y0 + S + 2 * margin, x0:x0 + S + 2 * margin]
                res = cv2.matchTemplate(win, np.ascontiguousarray(can[:, :, :3]),
                                        cv2.TM_CCOEFF_NORMED, mask=alpha)
                _, mx, _, loc = cv2.minMaxLoc(res)
                if best is None or mx > best[0]:
                    best = (float(mx), S, x0 + loc[0] + S // 2, y0 + loc[1] + S // 2)
            if best is not None:
                out.append({"score": best[0], "char": c, "S": best[1], "cx": best[2], "cy": best[3]})
        out.sort(key=lambda d: -d["score"])
        return out

    def _verify(self, frame: np.ndarray, v: dict) -> dict | None:
        H, W = frame.shape[:2]
        S = v["S"]
        margin = max(6, int(round(REFINE_MARGIN * H / 1080.0)))
        x0 = v["cx"] - S // 2 - margin
        y0 = v["cy"] - S // 2 - margin
        if x0 < 0 or y0 < 0 or x0 + S + 2 * margin > W or y0 + S + 2 * margin > H:
            return None
        bgr, alpha = self._verify_canvas(v["char"]["icon"], S)
        win = frame[y0:y0 + S + 2 * margin, x0:x0 + S + 2 * margin]
        res = cv2.matchTemplate(win, bgr, cv2.TM_CCOEFF_NORMED, mask=alpha)
        _, mx, _, loc = cv2.minMaxLoc(res)
        if mx >= self.min_score - VERIFY_TOLERANCE:
            return {"score": float(mx), "cx": x0 + loc[0] + S // 2, "cy": y0 + loc[1] + S // 2}
        return None

    # ---------- 对外 ----------
    def detect(self, frame: np.ndarray) -> Detection:
        H, W = frame.shape[:2]
        if H < 360 or W < 640:
            return Detection()
        layout, rows, active = self._select_layout(frame, H, W)
        if layout is None or active is None:
            return Detection(rows=rows, layout=layout)
        row_y = rows[active]["y"]
        slot = active

        # 稳态：校验上一帧命中的角色模板（位置/尺寸/布局都沿用）
        # 键鼠界面按行号比对；手柄界面队伍栏会整体滑动（剧情对话上移），按活跃行 y 坐标比对
        v = self._verified
        if v is not None and v["layout"] == layout:
            if layout == "kbm":
                same_row = v["row"] == active
            else:
                same_row = abs(v["row_y"] - row_y) <= 0.35 * LAYOUTS["pad"]["row_dy"] * H
            if same_row:
                chk = self._verify(frame, v)
                if chk is not None:
                    v.update(score=chk["score"], cx=chk["cx"], cy=chk["cy"])
                    S = v["S"]
                    box = (chk["cx"] - S // 2, chk["cy"] - S // 2, chk["cx"] + S // 2, chk["cy"] + S // 2)
                    c = v["char"]
                    return Detection(element=c["element"], name=c["name"], score=chk["score"],
                                     row=slot, active_row=slot, rows=rows, box=box, layout=layout,
                                     row_index=active)
                self._verified = None

        # 切人、切布局或首次：完整搜索
        ref = self._refine(frame, self._coarse(frame, row_y, H, W, layout), H, W)
        self.last_ranking = ref
        if ref and ref[0]["score"] >= self.min_score:
            t = ref[0]
            c = t["char"]
            self._verified = {"row": active, "row_y": row_y, "char": c, "S": t["S"], "cx": t["cx"],
                              "cy": t["cy"], "score": t["score"], "layout": layout}
            S = t["S"]
            box = (t["cx"] - S // 2, t["cy"] - S // 2, t["cx"] + S // 2, t["cy"] + S // 2)
            return Detection(element=c["element"], name=c["name"], score=t["score"],
                             row=slot, active_row=slot, rows=rows, box=box, layout=layout, row_index=active)
        return Detection(score=ref[0]["score"] if ref else 0.0, active_row=slot, rows=rows,
                         layout=layout, row_index=active)


# ---------- 调试标注 ----------
def draw_debug(frame: np.ndarray, det: Detection) -> np.ndarray:
    img = frame.copy()
    H, W = img.shape[:2]
    n = max(1, H // 720)
    for i, r in enumerate(det.rows):
        y = r["y"]
        x0, x1 = int(round(W + NAME_BOX[0] * H)), int(round(W + NAME_BOX[1] * H))
        y0, y1 = int(round(y + NAME_BOX[2] * H)), int(round(y + NAME_BOX[3] * H))
        cv2.rectangle(img, (x0, y0), (x1, y1), (0, 255, 0), n)
        bcx = int(round(W + BADGE_BOX[0] * H))
        bh, bv = int(round(BADGE_BOX[1] * H)), int(round(BADGE_BOX[2] * H))
        cv2.rectangle(img, (bcx - bh, int(round(y)) - bv), (bcx + bh, int(round(y)) + bv), (255, 200, 0), n)
        if det.layout == "pad":
            lbl = f"r{i+1} n={int(r['name_white'])} b={int(r['badge_white'])} bn={r['banner_diff']:.0f}"
        else:
            lbl = f"r{i+1} n={int(r['name_white'])} b={int(r['badge_white'])}"
        cv2.putText(img, lbl, (max(4, x0 - int(0.125 * H)), int(y + 4)), cv2.FONT_HERSHEY_SIMPLEX,
                    0.5 * max(0.7, H / 1080.0) * 1.6, (0, 255, 0), n, cv2.LINE_AA)
    idx = det.row_index if det.row_index is not None else det.active_row
    if idx is not None:
        y = int(det.rows[idx]["y"])
        cv2.line(img, (int(W - 0.27 * H), y), (W, y), (0, 215, 255), n)
    if det.box is not None:
        x0, y0, x1, y1 = det.box
        cv2.rectangle(img, (x0, y0), (x1, y1), (0, 215, 255), 2 * n)
    txt = f"{det.layout or '-'} | {det.element or 'unknown'} {det.score:.3f}"
    cv2.putText(img, txt, (int(W - 0.42 * H), int(H * 0.275)), cv2.FONT_HERSHEY_SIMPLEX,
                0.9 * max(0.7, H / 1080.0), (0, 215, 255), 2 * n, cv2.LINE_AA)
    return img