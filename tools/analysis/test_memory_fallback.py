# -*- coding: utf-8 -*-
"""用假共享内存自测 auto 直连 / 回退截屏 / memory-only 熄灯 三条路径。"""
import sys, threading
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import cv2, numpy as np
import main as m
from genshin_led import winutil
from genshin_led.config import load_config
from genshin_led.detector import ElementDetector


def imread(p):
    return cv2.imdecode(np.fromfile(str(p), dtype=np.uint8), cv2.IMREAD_COLOR)


class FakeCap:
    def __init__(self, f): self.frame = f
    def grab(self, r): return self.frame
    def close(self): pass


class FakeLed:
    connected = True; connection = "usb"
    def __init__(self): self.writes = []
    def set_color(self, r, g, b, force=False): self.writes.append((r, g, b)); return True
    def close(self): pass


class FakeShm:
    def __init__(self): self.available = True; self.name = "Fake"; self.frame = None; self.last_error = None
    def open(self): return True
    def close(self): self.available = False
    def read(self):
        if self.frame is None: return None
        return self.frame, {"age_ms": 7}


winutil.find_game_window = lambda procs: {"hwnd": 1, "left": 0, "top": 0, "width": 1920, "height": 1080}
cfg = load_config(); det = ElementDetector(min_score=cfg["min_score"])
gf2 = imread(ROOT / "tmp" / "hud_gf2.jpg"); pb = imread(ROOT / "tmp" / "hud_pb.jpg")
cap = FakeCap(pb); led = FakeLed(); stop = threading.Event(); pause = threading.Event()
status = {"text": "", "paused": False}
app = m.App(cfg, det, led, cap, stop, pause, status)

# 1) auto：共享内存有帧（雷），应走 memory 并忽略截屏的安柏（火）
shm = FakeShm(); shm.frame = gf2; app.shm = shm; app.frame_source_mode = "auto"
now = 1000.0
for _ in range(40):
    app.tick(now); now += 0.02
print("S1 source=", app.last_source, "target=", app.target)
assert app.last_source == "memory" and app.target == tuple(cfg["colors"]["electro"])
print("   status:", app.status_snapshot()[0])
assert "直连" in app.status_snapshot()[0]

# 2) auto：共享内存帧消失（过期），应回退截屏（pb=安柏/火）
shm.frame = None
for _ in range(40):
    app.tick(now); now += 0.02
print("S2 source=", app.last_source, "target=", app.target)
assert app.last_source == "screen" and app.target == tuple(cfg["colors"]["pyro"])

# 3) memory-only：没帧就当无游戏，宽限 4s 后熄灯
app.frame_source_mode = "memory"; shm.available = True; shm.frame = None
app._shm_next_open = 0; app._shm_last_hit = -1e9; app._shm_open_at = now
for _ in range(400):
    app.tick(now); now += 0.05
print("S3 source=", app.last_source, "win=", app.win is not None, "target=", app.target)
assert app.last_source is None and app.target == tuple(cfg["colors"]["off"])

# 4) auto 且无窗口无内存帧：宽限后熄灯（旧行为回归）
app.frame_source_mode = "auto"; shm.frame = None
saved_win = winutil.find_game_window
winutil.find_game_window = lambda procs: None
app.win = None; app._win_checked = -1e9
for _ in range(400):
    app.tick(now); now += 0.05
print("S4 source=", app.last_source, "target=", app.target)
assert app.last_source is None and app.target == tuple(cfg["colors"]["off"])
winutil.find_game_window = saved_win
print("MEMORY FALLBACK TESTS PASSED")