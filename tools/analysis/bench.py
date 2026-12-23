# -*- coding: utf-8 -*-
import sys, time
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import cv2, numpy as np
from genshin_led.detector import ElementDetector

def imread(p):
    return cv2.imdecode(np.fromfile(str(p), dtype=np.uint8), cv2.IMREAD_COLOR)

d = ElementDetector(min_score=0.80)
img = imread(ROOT / "tmp" / "hud_gf2.jpg")
t = time.perf_counter(); det = d.detect(img); print("first(full search):", round((time.perf_counter()-t)*1000,1), "ms", det.element, det.score)
ts=[]
for _ in range(30):
    t = time.perf_counter(); det = d.detect(img); ts.append((time.perf_counter()-t)*1000)
print("steady(verify) avg ms:", round(sum(ts)/len(ts),2), "max:", round(max(ts),2), det.element, det.score)

img2 = imread(ROOT / "tmp" / "hud_pb.jpg")
t = time.perf_counter(); det = d.detect(img2); print("switch person(full search):", round((time.perf_counter()-t)*1000,1), "ms", det.element, det.name, det.score)

# 无队伍栏画面（左上角裁剪再放大回 1920x1080 以外的纯色图）
blank = np.full((1080, 1920, 3), 30, np.uint8)
det = d.detect(blank); print("blank:", det.element, det.active_row, det.score)

# 菜单遮挡：把右侧队伍栏涂成深色
occl = img.copy(); occl[300:800, 1500:1920] = 25
t = time.perf_counter(); det = d.detect(occl); print("occluded:", round((time.perf_counter()-t)*1000,1), "ms", det.element, det.active_row)

# 切到第 2 行：把 hud_gf2 第 1 行整行（头像+名字+编号牌）与第 2 行交换，模拟 2 号在场
sw = img.copy()
y1 = int(0.3306*1080); y2 = int((0.3306+0.0847)*1080)
dy = y2 - y1
strip = img[y1-70:y1+70, 1400:1920].copy()
sw[y1-70:y1+70, 1400:1920] = sw[y2-70:y2+70, 1400:1920]
sw[y2-70:y2+70, 1400:1920] = strip
det = d.detect(sw); print("swapped rows:", det.element, det.name, det.score, "active_row=", det.active_row)