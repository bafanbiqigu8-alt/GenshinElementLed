# -*- coding: utf-8 -*-
"""Win32 小工具：DPI 感知、按进程名查找游戏窗口客户区。"""
from __future__ import annotations

import ctypes
import ctypes.wintypes as wt

user32 = ctypes.windll.user32
kernel32 = ctypes.windll.kernel32

PROCESS_QUERY_LIMITED_INFORMATION = 0x1000


def set_dpi_aware() -> None:
    """让进程使用物理像素坐标，避免高分屏缩放时截图/坐标错位。"""
    try:  # Win10 1703+: PER_MONITOR_AWARE_V2
        user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
        return
    except Exception:
        pass
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
        return
    except Exception:
        pass
    try:
        user32.SetProcessDPIAware()
    except Exception:
        pass


class RECT(ctypes.Structure):
    _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long),
                ("right", ctypes.c_long), ("bottom", ctypes.c_long)]


class POINT(ctypes.Structure):
    _fields_ = [("x", ctypes.c_long), ("y", ctypes.c_long)]


def _process_basename(pid: int) -> str:
    h = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not h:
        return ""
    try:
        buf = ctypes.create_unicode_buffer(1024)
        size = ctypes.c_ulong(1024)
        if kernel32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(size)):
            return buf.value.replace("/", "\\").split("\\")[-1].lower()
    finally:
        kernel32.CloseHandle(h)
    return ""


def find_game_window(process_names) -> dict | None:
    """按进程名查找可见的游戏主窗口，返回其客户区在屏幕上的矩形。

    返回: {"hwnd": int, "left": int, "top": int, "width": int, "height": int} 或 None
    """
    names = {n.lower() for n in process_names}
    found: list[int] = []

    @ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, wt.LPARAM)
    def _cb(hwnd, _lparam):
        if not user32.IsWindowVisible(hwnd):
            return True
        pid = wt.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        if pid.value and _process_basename(pid.value) in names:
            found.append(int(hwnd))
        return True

    user32.EnumWindows(_cb, 0)
    if not found:
        return None

    best = None
    for hwnd in found:
        if user32.IsIconic(hwnd):  # 最小化
            continue
        rc = RECT()
        if not user32.GetClientRect(hwnd, ctypes.byref(rc)):
            continue
        w, h = rc.right - rc.left, rc.bottom - rc.top
        if w < 320 or h < 180:
            continue
        pt = POINT(0, 0)
        user32.ClientToScreen(hwnd, ctypes.byref(pt))
        info = {"hwnd": hwnd, "left": pt.x, "top": pt.y, "width": int(w), "height": int(h)}
        if best is None or w * h > best["width"] * best["height"]:
            best = info
    return best


def primary_monitor_rect() -> dict:
    """主显示器整个屏幕的矩形（用于校准工具截全屏）。"""
    return {"left": 0, "top": 0,
            "width": int(user32.GetSystemMetrics(0)),
            "height": int(user32.GetSystemMetrics(1))}