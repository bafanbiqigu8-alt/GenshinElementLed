# -*- coding: utf-8 -*-
"""回归 + 新布局测试：3 张旧 1080p 键鼠图 + 1 张 1440p 键鼠图 + 2 张 1440p 手柄图。"""
import sys, time
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import cv2, numpy as np
from genshin_led.detector import ElementDetector

def imread(p):
    return cv2.imdecode(np.fromfile(str(p), dtype=np.uint8), cv2.IMREAD_COLOR)

cases = [
    ("tmp/hud_gf2.jpg", "kbm", "electro", "菲谢尔", 0.80),
    ("tmp/hud_gf.jpg", "kbm", "electro", "菲谢尔", 0.80),
    ("tmp/hud_pb.jpg", "kbm", "pyro", "安柏", 0.80),
    ("captures/calibrate_latest.png", "kbm", "geo", "娜维娅", 0.80),
    ("captures/live_now.png", "pad", "geo", "娜维娅", 0.80),
    ("captures/user_shot_0053.png", "pad", "geo", "娜维娅", 0.80),
    ("captures/live_now2.png", "pad", "hydro", "夜兰", 0.80),   # 剧情对话后队伍栏整体上移约 0.032H 的实时帧
    ("captures/sample_loading.png", None, None, None, 0.0),      # 游戏加载画面：应判为“找不到队伍栏”
]
d = ElementDetector(min_score=0.80)
ok_all = True
for rel, exp_layout, exp_el, exp_name, thr in cases:
    img = imread(ROOT / rel)
    t = time.perf_counter(); det = d.detect(img); ms = (time.perf_counter() - t) * 1000
    # 稳态耗时
    ts = []
    for _ in range(10):
        t = time.perf_counter(); d.detect(img); ts.append((time.perf_counter() - t) * 1000)
    v = d._verified
    good = (det.layout == exp_layout and det.element == exp_el and det.name == exp_name and det.score >= thr)
    ok_all &= good
    print(f"{'PASS' if good else 'FAIL'} {rel}: layout={det.layout} el={det.element} name={det.name} score={det.score:.3f} "
          f"active_row={det.active_row} S={v['S'] if v else '-'} cx={v['cx'] if v else '-'} cy={v['cy'] if v else '-'} "
          f"| full={ms:.0f}ms steady={sum(ts)/len(ts):.2f}ms")
print("ALL PASS" if ok_all else "SOME FAILED")