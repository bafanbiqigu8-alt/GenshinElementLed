# -*- coding: utf-8 -*-
"""在用户的 2560x1440 真实截图上测耗时。"""
import sys, time
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import cv2, numpy as np
from genshin_led.detector import ElementDetector
from genshin_led.capture import ScreenCapture
from genshin_led import winutil

img = cv2.imdecode(np.fromfile(str(ROOT / "captures" / "calibrate_latest.png"), dtype=np.uint8), cv2.IMREAD_COLOR)
print("shape:", img.shape)
d = ElementDetector(min_score=0.80)
t = time.perf_counter(); det = d.detect(img); print("full search:", round((time.perf_counter()-t)*1000,1), "ms ->", det.element, det.name, round(det.score,3))
ts = []
for _ in range(30):
    t = time.perf_counter(); det = d.detect(img); ts.append((time.perf_counter()-t)*1000)
print("verify avg:", round(sum(ts)/len(ts),2), "ms, max:", round(max(ts),2), "->", det.element, det.name, round(det.score,3))

# 实时抓一帧的耗时
winutil.set_dpi_aware()
win = winutil.find_game_window(["YuanShen.exe", "GenshinImpact.exe"])
print("win:", win)
if win:
    cap = ScreenCapture()
    ts=[]
    for _ in range(10):
        t=time.perf_counter(); f=cap.grab(win); ts.append((time.perf_counter()-t)*1000)
    print("grab avg:", round(sum(ts)/len(ts),2), "ms  frame:", f.shape)
    det = d.detect(f); print("live detect:", det.element, det.name, round(det.score,3), "active_row=", det.active_row)
    cap.close()