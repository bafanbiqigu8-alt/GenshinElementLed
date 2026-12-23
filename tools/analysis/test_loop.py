# -*- coding: utf-8 -*-
"""不依赖硬件/游戏的逻辑自测：伪造窗口+截屏+手柄，把主循环状态机整条跑一遍。"""
import sys, time, threading, logging
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
logging.basicConfig(level=logging.INFO, format="%(asctime)s [%(levelname)s] %(message)s", datefmt="%H:%M:%S")

import cv2, numpy as np
import main as m
from genshin_led import winutil
from genshin_led.config import load_config
from genshin_led.detector import ElementDetector


def imread(p):
    return cv2.imdecode(np.fromfile(str(p), dtype=np.uint8), cv2.IMREAD_COLOR)


class FakeCap:
    def __init__(self, frame): self.frame = frame
    def grab(self, rect): return self.frame
    def close(self): pass


class FakeLed:
    def __init__(self, fail_until=0):
        self.connected = True; self.connection = "usb"; self.writes = []; self.closed = False
        self.fail_until = fail_until
    def set_color(self, r, g, b, force=False):
        if not self.connected or self._t < self.fail_until:
            raise ConnectionError("fake disconnected")
        c = (r, g, b)
        if not force and self.writes and self.writes[-1][1] == c:
            return False
        self.writes.append((self._t, c)); return True
    def close(self): self.closed = True


# ---- 模拟窗口存在 ----
FAKE_WIN = {"hwnd": 1, "left": 0, "top": 0, "width": 1920, "height": 1080}
state = {"win": FAKE_WIN}
winutil.find_game_window = lambda procs: state["win"]

cfg = load_config()
cfg["frame_source"] = "screen"   # 逻辑自测用假截屏，禁用真实共享内存直连
det = ElementDetector(min_score=cfg["min_score"])
gf2 = imread(ROOT / "tmp" / "hud_gf2.jpg")
pb = imread(ROOT / "tmp" / "hud_pb.jpg")
blank = np.full((1080, 1920, 3), 30, np.uint8)

cap = FakeCap(gf2)
led = FakeLed()
stop = threading.Event(); pause = threading.Event()
status = {"text": "启动中…", "paused": False}
app = m.App(cfg, det, led, cap, stop, pause, status)
app.on_status = lambda t, c: print("  STATUS:", t, c)

now = 1000.0
def run(seconds, frame=None):
    global now
    if frame is not None:
        cap.frame = frame
    t_end = now + seconds
    while now < t_end:
        led._t = now
        app.tick(now)
        text, rgb = app.status_snapshot()
        if text != status.get("text") or rgb != status.get("rgb"):
            status.update(text=text, rgb=rgb); app.on_status(text, rgb)
        now += 0.05

print("== 1) hud_gf2（菲谢尔/雷）在队伍栏 ==")
run(1.2)
print("   target:", app.target, "current:", app.current, "writes:", len(led.writes), "last:", led.writes[-1][1])
assert app.target == tuple(cfg["colors"]["electro"]), app.target
assert led.writes[-1][1] == tuple(cfg["colors"]["electro"])

print("== 2) 切到 hud_pb（安柏/火），模拟切人 ==")
run(1.0, pb)
print("   target:", app.target, "current:", app.current, "last:", led.writes[-1][1])
assert app.target == tuple(cfg["colors"]["pyro"]), app.target
assert led.writes[-1][1] == tuple(cfg["colors"]["pyro"])

print("== 3) 过场/菜单：截到没有队伍栏的画面，应保持火色 ==")
n_before = len(led.writes)
run(0.8, blank)
print("   target:", app.target, "新增写入:", len(led.writes) - n_before)
assert app.target == tuple(cfg["colors"]["pyro"])

print("== 4) 切回游戏画面（gf2 雷），再最小化窗口 5 秒，宽限后应熄灯 ==")
run(0.8, gf2)
assert app.target == tuple(cfg["colors"]["electro"])
state["win"] = None
run(3.0)
print("   3s 无窗口 target:", app.target, "（宽限 4s 内保持）")
assert app.target == tuple(cfg["colors"]["electro"])
run(2.0)
print("   5s 无窗口 target:", app.target)
assert app.target == tuple(cfg["colors"]["off"])

print("== 5) 手柄中途断开 3 秒再回连，应自动重连并补写目标色 ==")
state["win"] = FAKE_WIN
run(1.0, gf2)
led.connected = False
run(2.0)
print("   断开期间 current:", app.current, "led_ok:", app.led_ok)
led.connected = True; led.fail_until = now - 1
run(4.5)   # 重试间隔 3s
print("   回连后 last write:", led.writes[-1][1], "led_ok:", app.led_ok)
assert app.led_ok is True and led.writes[-1][1] == tuple(cfg["colors"]["electro"])

print("== 6) 退出恢复默认蓝 ==")
app.shutdown()
print("   last write:", led.writes[-1][1])
assert led.writes[-1][1] == tuple(cfg["restore_color_on_exit"])
print("ALL LOGIC TESTS PASSED")