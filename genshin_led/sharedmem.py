# -*- coding: utf-8 -*-
"""胡桃插件注入模块的共享内存读端。

注入到原神进程的 GenshinElementLedHook.dll 会在进程内抓取右侧队伍栏窄条（BGRA），
写进命名共享内存 Local\\GenshinElementLed_Frame；本模块把它读成与截屏版相同格式的
(H, W, 3) BGR 帧（只填右侧窄条区域，其余为 0，detector 只关心右侧区域）。
"""
from __future__ import annotations

import ctypes
import ctypes.wintypes as wt
import struct
import time

import numpy as np

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.OpenFileMappingW.restype = wt.HANDLE
k32.OpenFileMappingW.argtypes = [wt.DWORD, wt.BOOL, wt.LPCWSTR]
k32.MapViewOfFile.restype = ctypes.c_void_p
k32.MapViewOfFile.argtypes = [wt.HANDLE, wt.DWORD, wt.DWORD, wt.DWORD, ctypes.c_size_t]
k32.UnmapViewOfFile.argtypes = [ctypes.c_void_p]
k32.CloseHandle.argtypes = [wt.HANDLE]
k32.GetTickCount64.restype = ctypes.c_uint64

FILE_MAP_READ = 0x0004
MAGIC = 0x31454C47  # "GLE1"
HEADER_FMT = "<IIIIiiiiiiQiiII"
HEADER_SIZE = struct.calcsize(HEADER_FMT)
assert HEADER_SIZE == 64, HEADER_SIZE
SHM_CAPACITY = 8 * 1024 * 1024

STATUS_CN = {0: "初始化", 1: "正常", 2: "未找到游戏窗口", 3: "抓取失败"}


class SharedFrameSource:
    """读取注入模块写入的共享内存帧。open() 失败时 available=False，调用方应回退截屏识别。"""

    def __init__(self, name: str = "Local\\GenshinElementLed_Frame", stale_ms: int = 800):
        self.name = name
        self.stale_ms = int(stale_ms)
        self._handle = None
        self._addr = None
        self._frame: np.ndarray | None = None
        self._frame_key = None
        self.available = False
        self.last_error = ""
        self.success_count = 0
        self.torn_count = 0
        self.last_info: dict | None = None

    # ---- 生命周期 ----
    def open(self) -> bool:
        self.close()
        h = k32.OpenFileMappingW(FILE_MAP_READ, False, self.name)
        if not h:
            self.last_error = f"OpenFileMapping 失败 (err={ctypes.get_last_error()})"
            self.available = False
            return False
        addr = k32.MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0)
        if not addr:
            self.last_error = f"MapViewOfFile 失败 (err={ctypes.get_last_error()})"
            k32.CloseHandle(h)
            self.available = False
            return False
        self._handle = h
        self._addr = addr
        self.available = True
        self.last_error = ""
        return True

    def close(self) -> None:
        if self._addr:
            k32.UnmapViewOfFile(self._addr)
            self._addr = None
        if self._handle:
            k32.CloseHandle(self._handle)
            self._handle = None
        self.available = False

    # ---- 头读取 ----
    def _header(self) -> dict:
        buf = ctypes.string_at(self._addr, HEADER_SIZE)
        (magic, version, seq, status, full_w, full_h, x0, strip_w, strip_h,
         fmt, ts, target_pid, writer_pid, flags, reserved) = struct.unpack(HEADER_FMT, buf)
        return {
            "magic": magic, "version": version, "seq": seq, "status": status,
            "full_w": full_w, "full_h": full_h, "x0": x0,
            "strip_w": strip_w, "strip_h": strip_h, "format": fmt,
            "timestamp": ts, "target_pid": target_pid, "writer_pid": writer_pid,
            "flags": flags,
        }

    def peek(self) -> dict | None:
        """只读头部，不拷贝像素（用于状态显示/排查）。"""
        if not self._addr:
            return None
        try:
            h = self._header()
        except Exception:
            return None
        now = int(k32.GetTickCount64())
        h["age_ms"] = max(0, now - h["timestamp"]) if h["timestamp"] else -1
        h["status_cn"] = STATUS_CN.get(h["status"], str(h["status"]))
        return h

    # ---- 读一帧 ----
    def read(self, buf: np.ndarray | None = None):
        """返回 (frame_bgr, info) 或 None。

        frame_bgr 为 (full_h, full_w, 3) BGR uint8；若传入 buf 且尺寸一致则复用（避免频繁分配）。
        任何不一致（未写入、过期、撕裂、尺寸非法）都返回 None，由调用方决定回退或保持。
        """
        if not self._addr:
            return None
        try:
            h1 = self._header()
            if h1["magic"] != MAGIC or h1["status"] != 1 or h1["seq"] == 0:
                return None
            if h1["format"] != 1:
                return None
            full_w, full_h, x0, strip_w, strip_h = h1["full_w"], h1["full_h"], h1["x0"], h1["strip_w"], h1["strip_h"]
            if not (0 < strip_w <= full_w and 0 < strip_h <= full_h and 0 <= x0 and x0 + strip_w <= full_w):
                return None
            if full_w < 640 or full_h < 360 or full_w > 7680 or full_h > 4320:
                return None
            pixels = strip_w * strip_h * 4
            if HEADER_SIZE + pixels > SHM_CAPACITY:
                return None
            now = int(k32.GetTickCount64())
            age_ms = now - h1["timestamp"]
            if age_ms < 0 or age_ms > self.stale_ms:
                return None

            key = (full_h, full_w)
            if buf is not None and buf.shape == (full_h, full_w, 3):
                frame = buf
            elif self._frame is not None and self._frame_key == key:
                frame = self._frame
            else:
                frame = np.zeros((full_h, full_w, 3), dtype=np.uint8)
                self._frame = frame
                self._frame_key = key

            # 只读右侧窄条并直接铺到 BGR 帧的对应位置（共享内存里是 BGRA）
            strip = np.frombuffer(
                (ctypes.c_uint8 * pixels).from_address(self._addr + HEADER_SIZE),
                dtype=np.uint8,
            ).reshape(strip_h, strip_w, 4)
            frame[:, x0:x0 + strip_w, :] = strip[:, :, :3]

            h2 = self._header()
            if h2["seq"] != h1["seq"]:
                self.torn_count += 1
                return None

            self.success_count += 1
            h1["age_ms"] = max(0, now - h1["timestamp"])
            self.last_info = h1
            info = {
                "age_ms": h1["age_ms"], "seq": h1["seq"],
                "writer_pid": h1["writer_pid"], "target_pid": h1["target_pid"],
                "full_w": full_w, "full_h": full_h,
                "strip_w": strip_w, "strip_h": strip_h, "x0": x0,
                "flags": h1["flags"],
            }
            return frame, info
        except Exception as e:  # 共享内存被对方卸载等异常
            self.last_error = str(e)
            return None


def wait_for_shm(name: str = "Local\\GenshinElementLed_Frame", timeout_s: float = 10.0) -> bool:
    src = SharedFrameSource(name)
    end = time.monotonic() + timeout_s
    while time.monotonic() < end:
        if src.open():
            h = src.peek()
            if h and h["status"] == 1:
                src.close()
                return True
            src.close()
        time.sleep(0.05)
    return False