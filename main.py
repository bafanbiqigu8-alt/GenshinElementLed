# -*- coding: utf-8 -*-
"""原神 · DualSense 元素灯效（屏幕识别版）

根据原神 HUD 右侧队伍栏判断当前场上角色，把 DualSense 灯条渐变为对应元素颜色。
纯屏幕识别：不读游戏内存、不注入、不修改任何游戏文件。

用法（在 D:\\GenshinElementLed 下）：
  .venv\\Scripts\\python.exe main.py              # 后台运行（有托盘图标）
  .venv\\Scripts\\python.exe main.py --console    # 控制台模式，日志直接打印
  .venv\\Scripts\\python.exe main.py --debug      # 控制台 + 详细日志
  .venv\\Scripts\\python.exe main.py --once       # 只检测一次，自检用
"""
from __future__ import annotations

import argparse
import ctypes
import logging
import os
import sys
import threading
import time
from logging.handlers import RotatingFileHandler
from pathlib import Path

import cv2

ROOT = Path(__file__).resolve().parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from genshin_led import winutil
from genshin_led.capture import ScreenCapture
from genshin_led.config import load_config
from genshin_led.detector import ELEMENT_CN, LAYOUT_CN, ElementDetector
from genshin_led.dualsense import DualSenseLED
from genshin_led.sharedmem import SharedFrameSource

log = logging.getLogger("genshin_led")
MUTEX_NAME = "Local\\GenshinElementLed_SingleInstance"


# ---------------- 颜色小工具 ----------------
def _lerp(a, b, t: float):
    t = max(0.0, min(1.0, t))
    return (int(round(a[0] + (b[0] - a[0]) * t)),
            int(round(a[1] + (b[1] - a[1]) * t)),
            int(round(a[2] + (b[2] - a[2]) * t)))


# ---------------- 主逻辑 ----------------
class App:
    def __init__(self, cfg, detector, led, cap, stop_event, pause_event, status):
        self.cfg = cfg
        self.detector = detector
        self.led = led
        self.cap = cap
        self.stop = stop_event
        self.pause = pause_event
        self.status = status
        self.on_status = None  # 回调: (text, rgb)

        self.poll = max(0.03, cfg["poll_interval_ms"] / 1000.0)
        self.fade = max(0.0, cfg["fade_ms"] / 1000.0)
        self.colors = {k: tuple(int(x) for x in v) for k, v in cfg["colors"].items()}
        self.restore = tuple(int(x) for x in cfg["restore_color_on_exit"])
        self.grace = float(cfg["no_game_grace_s"])
        self.hold = float(cfg["unknown_hold_s"])

        self.win = None
        self._win_checked = 0.0
        self.no_game_since = None

        # ---- 共享内存直连（胡桃插件注入模块） ----
        self.frame_source_mode = str(cfg.get("frame_source", "auto")).lower()
        shm_cfg = cfg.get("shared_memory") or {}
        self.shm = None
        if self.frame_source_mode in ("auto", "memory"):
            self.shm = SharedFrameSource(
                name=shm_cfg.get("name", "Local\\GenshinElementLed_Frame"),
                stale_ms=int(shm_cfg.get("stale_ms", 800)),
            )
        self.shm_poll = max(0.008, float(shm_cfg.get("poll_interval_ms", 16)) / 1000.0)
        self._shm_next_open = 0.0
        self._shm_open_at = -1e9
        self._shm_last_hit = -1e9
        self.last_source = None          # "memory" | "screen" | None
        self._last_source_logged = None
        self.last_mem_info = None

        self.last_det = None
        self.last_element = None
        self.last_seen = 0.0

        self.target = self.colors["off"]
        self.current = self.colors["off"]
        self.trans = None

        self.need_force = True
        self.led_retry_at = 0.0
        self.led_ok = False
        self._led_warn_at = -1e9
        self.dll_controls = False  # 注入 DLL 自带灯控（共享内存 flags bit0）时 Python 只读不写

    # ---- 灯光 ----
    def write_led(self, now: float, color) -> None:
        color = (int(color[0]), int(color[1]), int(color[2]))
        if color == self.current and not self.need_force and self.led.connected:
            return
        if not self.led.connected and now < self.led_retry_at:
            self.current = color
            return
        try:
            self.led.set_color(*color, force=self.need_force or color != self.current)
            self.need_force = False
            self.current = color
            if not self.led_ok:
                self.led_ok = True
                log.info("DualSense 灯条已连接（%s）", (self.led.connection or "?").upper())
        except ConnectionError as e:
            self.current = color
            self.need_force = True
            self.led_ok = False
            self.led_retry_at = now + 3.0
            if now - self._led_warn_at > 20.0:
                self._led_warn_at = now
                log.warning("DualSense 不可用：%s（每 3 秒自动重试）", e)

    def _compute_target(self, now: float, det, in_game: bool | None = None):
        c = self.colors
        if in_game is None:
            in_game = self.win is not None
        if in_game:
            if det is not None and det.element is not None:
                return c[det.element]
            if det is not None and det.active_row is not None:
                # 人在场、但认不出角色（旅行者/新角色/头像被遮挡）
                if self.last_element is not None and (now - self.last_seen) <= self.hold:
                    return c[self.last_element]
                return c["unknown"]
            # 看不到队伍栏（菜单/对话/过场/加载）：保持上次元素色
            if self.last_element is not None:
                return c[self.last_element]
            return c["off"]
        # 没有游戏窗口
        if self.no_game_since is not None and (now - self.no_game_since) > self.grace:
            self.last_element = None
            return c["off"]
        if self.last_element is not None:
            return c[self.last_element]
        return c["off"]

    # ---- 共享内存直连 ----
    def _try_memory(self, now: float):
        if self.shm is None:
            return None
        if not self.shm.available:
            if now < self._shm_next_open:
                return None
            self._shm_next_open = now + 1.0
            if not self.shm.open():
                return None
            self._shm_open_at = now
            log.info("发现胡桃插件共享内存 %s，尝试直连", self.shm.name)
        for _ in range(3):
            r = self.shm.read()
            if r is not None:
                self.last_mem_info = r[1]
                self._shm_last_hit = now
                return r[0]
        # 已打开但迟迟没有新鲜帧（游戏重启/模块卸载）：关掉，稍后重连
        if now - max(self._shm_last_hit, self._shm_open_at) > 2.0:
            self.shm.close()
            self._shm_next_open = now + 1.0
        return None

    # ---- 单帧推进 ----
    def tick(self, now: float) -> None:
        if now - self._win_checked >= 0.8:
            self.win = winutil.find_game_window(self.cfg["game_processes"])
            self._win_checked = now

        frame = None
        source = None
        if self.shm is not None:
            frame = self._try_memory(now)
            if frame is not None:
                source = "memory"

        # 注入模块自带灯控（共享内存头 flags bit0=1）：Python 全程退让，不识别、不写手柄。
        # 不能依赖「本次是否读到帧」：读帧可能因 seqlock 撕裂/帧过期失败，但只要共享内存头在就看 flags，
        # 否则某次读帧失败会回退屏幕识别并抢写手柄，和 DLL 双写打架。
        if self.shm is not None and self.shm.available:
            hdr = self.shm.peek()
            flags = int((hdr or {}).get("flags", 0) or 0)
            if flags & 1:
                if not self.dll_controls:
                    self.dll_controls = True
                    log.info("检测到注入模块已内置灯控（flags bit0=1），Python 灯控退让：不识别、不写手柄")
                self.last_source = "memory"
                return
            if self.dll_controls:
                self.dll_controls = False
                self.need_force = True
                log.info("注入模块灯控已关闭（flags bit0=0），Python 灯控恢复")

        if frame is None and self.win is not None and self.frame_source_mode != "memory":
            try:
                frame = self.cap.grab(self.win)
                source = "screen"
            except Exception as e:  # 窗口刚关闭/切换全屏瞬间
                log.debug("截屏失败: %s", e)
                frame = None

        if self.frame_source_mode == "memory":
            in_game = frame is not None      # 只用直连：没帧就当无游戏（宽限后熄灯）
        else:
            in_game = frame is not None or self.win is not None
        if in_game:
            self.no_game_since = None
        elif self.no_game_since is None:
            self.no_game_since = now

        self.last_source = source
        if source != self._last_source_logged:
            self._last_source_logged = source
            if source == "memory":
                log.info("已接入进程内直连（胡桃插件共享内存），跳过截屏")
            elif source == "screen":
                log.info("使用屏幕识别（未检测到插件共享内存）")

        det = None
        if frame is not None:
            det = self.detector.detect(frame)
            self.last_det = det
            if det.element is not None:
                if det.element != self.last_element:
                    log.info("当前角色: %s（%s） 置信度 %.3f 第%s行 [%s]",
                             det.name, det.element_cn, det.score, (det.active_row or 0) + 1,
                             LAYOUT_CN.get(det.layout or "", det.layout or "-"))
                self.last_element = det.element
                self.last_seen = now

        target = self._compute_target(now, det, in_game)
        if target != self.target:
            self.target = target
            if self.fade > 0 and self.current != target:
                self.trans = {"from": self.current, "to": target, "start": now}
            else:
                self.trans = None

        color = self.target
        if self.trans is not None:
            t = (now - self.trans["start"]) / self.fade
            if t >= 1.0:
                self.trans = None
                color = self.target
            else:
                color = _lerp(self.trans["from"], self.trans["to"], t)
        self.write_led(now, color)

    # ---- 托盘状态 ----
    def status_snapshot(self):
        if self.dll_controls:
            txt = "灯效由注入模块直接控制（Python 待命）"
            if self.led.connected:
                txt += f" | 手柄 {self.led.connection.upper()}"
            else:
                txt += " | 手柄未连接"
            return txt, self.current
        tag = ""
        if self.last_source == "memory":
            age = (self.last_mem_info or {}).get("age_ms")
            tag = f"直连{age}ms " if age is not None else "直连 "
        if self.win is None and self.last_source != "memory":
            txt = "未找到原神窗口"
        elif self.last_det is not None and self.last_det.element is not None:
            txt = f"{tag}{self.last_det.name} · {self.last_det.element_cn}"
        elif self.last_element is not None:
            txt = f"{tag}保持 {ELEMENT_CN.get(self.last_element, self.last_element)} 色（未在队伍栏）"
        else:
            txt = f"{tag}游戏中 · 未识别到队伍栏"
        if self.led.connected:
            txt += f" | 手柄 {self.led.connection.upper()}"
        else:
            txt += " | 手柄未连接"
        return txt, self.current

    def shutdown(self) -> None:
        if self.shm is not None:
            try:
                self.shm.close()
            except Exception:
                pass
        try:
            if self.dll_controls:
                log.info("注入模块正在控灯，Python 退出时不改写手柄灯条")
            else:
                self.led.set_color(*self.restore, force=True)
                log.info("灯条已恢复默认蓝色")
        except Exception as e:
            log.debug("退出恢复灯色失败（可能手柄未连接）: %s", e)
        self.led.close()


# ---------------- 托盘 ----------------
def _tray_image(rgb):
    from PIL import Image, ImageDraw
    img = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    r, g, b = (min(255, int(c * 0.9 + 28)) for c in rgb)
    d.ellipse((4, 4, 60, 60), fill=(r, g, b, 255), outline=(255, 255, 255, 255), width=4)
    d.rounded_rectangle((19, 28, 45, 36), radius=4, fill=(255, 255, 255, 235))
    return img


def start_tray(app: App, stop_event, pause_event, status):
    import pystray

    holder = {"icon": None}

    def on_status(text, rgb):
        icon = holder["icon"]
        if icon is None:
            return
        try:
            icon.icon = _tray_image(rgb)
            icon.update_menu()
        except Exception:
            pass

    def toggle(icon, item):
        if pause_event.is_set():
            pause_event.clear()
            status["paused"] = False
            app.need_force = True
        else:
            pause_event.set()
            status["paused"] = True
        icon.update_menu()

    def open_folder(icon, item):
        try:
            os.startfile(str(ROOT))
        except Exception:
            pass

    def quit_app(icon, item):
        stop_event.set()
        icon.stop()

    def status_text(item):
        t = status.get("text", "启动中…")
        if pause_event.is_set():
            t += "（已暂停）"
        return t

    menu = pystray.Menu(
        pystray.MenuItem(status_text, None, enabled=False),
        pystray.Menu.SEPARATOR,
        pystray.MenuItem("暂停灯效 / 继续", toggle),
        pystray.MenuItem("打开程序目录", open_folder),
        pystray.Menu.SEPARATOR,
        pystray.MenuItem("退出", quit_app),
    )
    icon = pystray.Icon("genshin_element_led", _tray_image((200, 200, 210)), "原神 · 元素灯效", menu)
    holder["icon"] = icon
    app.on_status = on_status
    th = threading.Thread(target=icon.run, daemon=True, name="tray")
    th.start()
    return icon


# ---------------- 启动辅助 ----------------
def setup_logging(console: bool, debug: bool) -> None:
    log.setLevel(logging.DEBUG if debug else logging.INFO)
    fmt = logging.Formatter("%(asctime)s [%(levelname)s] %(message)s", "%H:%M:%S")
    fh = RotatingFileHandler(ROOT / "genshin_led.log", maxBytes=512 * 1024, backupCount=2, encoding="utf-8")
    fh.setFormatter(fmt)
    log.addHandler(fh)
    if console or debug:
        sh = logging.StreamHandler(sys.stdout)
        sh.setFormatter(fmt)
        log.addHandler(sh)
    log.propagate = False


def acquire_single_instance():
    kernel32 = ctypes.windll.kernel32
    kernel32.SetLastError(0)
    h = kernel32.CreateMutexW(None, False, MUTEX_NAME)
    if h and kernel32.GetLastError() == 183:  # ERROR_ALREADY_EXISTS
        return None
    return h


def _print_detection(win_info: str, det) -> None:
    rows_txt = " | ".join(f"名字{int(r['name_white'])}/编号{int(r['badge_white'])}" for r in det.rows)
    print(win_info)
    print(f"每行白像素: {rows_txt}  横幅差: " +
          " | ".join(f"{r['banner_diff']:.1f}" for r in det.rows))
    print(f"布局={det.layout} 活跃行={det.active_row} 元素={det.element} 角色={det.name} 置信度={det.score:.3f}")


def run_once(cfg: dict) -> int:
    winutil.set_dpi_aware()
    cv2.setNumThreads(1)   # 小图识别单线程更快，开多线程反而被调度拖慢
    detector = ElementDetector(min_score=cfg["min_score"])

    # 1) 优先尝试胡桃插件共享内存直连
    mode = str(cfg.get("frame_source", "auto")).lower()
    if mode in ("auto", "memory"):
        shm_cfg = cfg.get("shared_memory") or {}
        src = SharedFrameSource(
            name=shm_cfg.get("name", "Local\\GenshinElementLed_Frame"),
            stale_ms=max(2000, int(shm_cfg.get("stale_ms", 800))),  # --once 放宽过期时间方便排查
        )
        if src.open():
            try:
                r = None
                for _ in range(80):
                    r = src.read()
                    if r is not None:
                        break
                    time.sleep(0.004)
                if r is not None:
                    frame, info = r
                    det = detector.detect(frame)
                    _print_detection(
                        f"帧来源: 共享内存直连 (写入进程 pid {info['writer_pid']}, 帧龄 {info['age_ms']}ms, "
                        f"{info['full_w']}x{info['full_h']} 窄条 x0={info['x0']} w={info['strip_w']})",
                        det)
                    return 0 if det.element else 1
                h = src.peek()
                print(f"共享内存存在但暂无可读新帧: {h}")
            finally:
                src.close()
        if mode == "memory":
            print("frame_source=memory 但没有可用的共享内存帧（确认胡桃插件已注入、游戏正在运行）:",
                  src.last_error or "无")
            return 2

    # 2) 回退屏幕识别
    win = winutil.find_game_window(cfg["game_processes"])
    if win is None:
        print("未找到原神窗口。请先把游戏切到前台（或改 config.json 的 game_processes），"
              "也可以用 tools\\calibrate.py --exe 实时诊断。")
        return 2
    cap = ScreenCapture()
    try:
        frame = cap.grab(win)
    finally:
        cap.close()
    det = detector.detect(frame)
    _print_detection(
        f"帧来源: 屏幕识别  窗口 {win['width']}x{win['height']} @({win['left']},{win['top']})", det)
    return 0 if det.element else 1


def main() -> int:
    ap = argparse.ArgumentParser(description="原神 · DualSense 元素灯效（屏幕识别版）")
    ap.add_argument("--console", action="store_true", help="控制台模式输出日志")
    ap.add_argument("--debug", action="store_true", help="详细日志（隐含 --console）")
    ap.add_argument("--once", action="store_true", help="只检测一次并打印结果")
    ap.add_argument("--no-single", action="store_true", help="允许多开（一般不需要）")
    args = ap.parse_args()

    winutil.set_dpi_aware()
    cv2.setNumThreads(1)   # OpenCV 默认多线程在 60fps 小图识别下会空转吃满多核，单线程反而更快更省
    cfg = load_config()
    setup_logging(console=args.console or args.debug, debug=args.debug)

    if args.once:
        return run_once(cfg)

    mutex = None
    if not args.no_single:
        mutex = acquire_single_instance()
        if mutex is None:
            log.warning("已有一个「原神元素灯效」在运行，本次启动取消")
            if args.console or args.debug:
                print("已有一个实例在运行。")
            return 0

    detector = ElementDetector(min_score=cfg["min_score"])
    led = DualSenseLED(brightness=cfg["led_brightness"])
    cap = ScreenCapture()
    stop_event = threading.Event()
    pause_event = threading.Event()
    status = {"text": "启动中…", "paused": False}
    app = App(cfg, detector, led, cap, stop_event, pause_event, status)

    console_mode = args.console or args.debug
    tray_icon = None
    if not console_mode:
        try:
            tray_icon = start_tray(app, stop_event, pause_event, status)
        except Exception as e:
            log.warning("托盘图标不可用，后台静默运行（日志写入 genshin_led.log）: %s", e)

    log.info("原神元素灯效已启动（帧来源 %s：屏幕识别轮询 %dms / 插件直连轮询 %dms，渐变 %dms）",
             cfg.get("frame_source", "auto"), cfg["poll_interval_ms"],
             int(round(app.shm_poll * 1000)), cfg["fade_ms"])
    was_paused = False
    try:
        while not stop_event.is_set():
            if pause_event.is_set():
                if not was_paused:
                    was_paused = True
                    log.info("已暂停")
                stop_event.wait(0.15)
                continue
            if was_paused:
                was_paused = False
                app.need_force = True
                app._win_checked = 0.0
                log.info("已继续")
            now = time.monotonic()
            app.tick(now)
            text, rgb = app.status_snapshot()
            if text != status.get("text") or rgb != status.get("rgb"):
                status.update(text=text, rgb=rgb)
                if app.on_status:
                    app.on_status(text, rgb)
            if app.last_source == "memory":
                wait = app.shm_poll           # 直连：十几毫秒一轮
            else:
                wait = app.poll               # 屏幕识别：默认 120ms 一轮
            if app.trans is not None or app.need_force:
                wait = min(wait, 0.03)
            stop_event.wait(max(0.005, wait))
    except KeyboardInterrupt:
        log.info("收到 Ctrl+C，退出")
    finally:
        app.shutdown()
        if tray_icon is not None:
            try:
                tray_icon.stop()
            except Exception:
                pass
        try:
            cap.close()
        except Exception:
            pass
        log.info("已退出")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())