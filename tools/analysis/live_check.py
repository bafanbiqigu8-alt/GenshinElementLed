# -*- coding: utf-8 -*-
"""抓一帧当前游戏窗口并存图+打印诊断信息。"""
import sys, time
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import cv2, numpy as np
from genshin_led import winutil
from genshin_led.capture import ScreenCapture
from genshin_led.detector import ElementDetector

winutil.set_dpi_aware()
win = winutil.find_game_window(["YuanShen.exe", "GenshinImpact.exe"])
print("win:", win)
if win:
    cap = ScreenCapture()
    f = cap.grab(win); cap.close()
    out = ROOT / "captures" / "live_now.png"
    ok, buf = cv2.imencode(".png", f); buf.tofile(str(out))
    print("mean brightness:", round(float(f.mean()), 1), "->", out)
    d = ElementDetector(min_score=0.80)
    det = d.detect(f)
    print("rows:", [(int(r["name_white"]), int(r["badge_white"])) for r in det.rows], "active:", det.active_row)
    print("ranking:", [(c["char"]["name"], round(c["score"], 3)) for c in d.last_ranking[:4]])
    print("result:", det.element, det.name, round(det.score, 3))