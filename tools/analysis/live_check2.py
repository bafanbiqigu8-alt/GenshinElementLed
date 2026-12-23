# -*- coding: utf-8 -*-
"""抓一帧当前游戏窗口存成 live_now2.png(+预览) 并打印识别信息。"""
import sys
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
    cap = ScreenCapture(); f = cap.grab(win); cap.close()
    ok, buf = cv2.imencode(".png", f); buf.tofile(str(ROOT / "captures" / "live_now2.png"))
    small = cv2.resize(f, (1280, 720), interpolation=cv2.INTER_AREA)
    cv2.imencode(".jpg", small, [cv2.IMWRITE_JPEG_QUALITY, 82])[1].tofile(str(ROOT / "captures" / "_live_now2_small.jpg"))
    right = f[380:900, 1950:2560]
    cv2.imencode(".png", right)[1].tofile(str(ROOT / "captures" / "_live_now2_right.png"))
    d = ElementDetector(min_score=0.80)
    det = d.detect(f)
    print("layout:", det.layout, "active:", det.active_row, "rows:", [(round(r["name_white"]), round(r["badge_white"]), round(r["banner_diff"], 1)) for r in det.rows])
    print("ranking:", [(c["char"]["name"], round(c["score"], 3)) for c in d.last_ranking[:4]])
    print("result:", det.element, det.name, round(det.score, 3))