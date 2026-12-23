# -*- coding: utf-8 -*-
"""托盘冒烟测试：确认 pystray 能创建图标并在独立线程里正常跑、能更新颜色/菜单后正常退出。"""
import sys, time, threading, logging
sys.path.insert(0, r"D:\GenshinElementLed")
logging.basicConfig(level=logging.INFO)
import main as m


class Stub:
    need_force = False


stop = threading.Event(); pause = threading.Event(); status = {"text": "测试中…", "paused": False}
icon = m.start_tray(Stub(), stop, pause, status)
time.sleep(2.0)
print("tray visible:", bool(icon.visible))
assert icon.visible
# 模拟状态更新（改图标颜色 + 菜单文字）
for i, (t, c) in enumerate([("菲谢尔 · 雷 | 手柄 USB", (160, 70, 255)), ("安柏 · 火 | 手柄未连接", (255, 60, 20))]):
    status.update(text=t, rgb=c)
    icon.icon = m._tray_image(c)
    icon.update_menu()
    time.sleep(0.4)
pause.set(); icon.update_menu(); time.sleep(0.3); pause.clear(); icon.update_menu(); time.sleep(0.3)
icon.stop()
print("tray stop ok, visible now:", bool(icon.visible))
print("TRAY SMOKE PASSED")