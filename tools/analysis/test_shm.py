# -*- coding: utf-8 -*-
"""测试：在独立进程加载注入 DLL -> 写共享内存 -> Python 读帧 -> detector 识别。"""
import ctypes
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(r"D:\GenshinElementLed")
sys.path.insert(0, str(ROOT))

import numpy as np

from genshin_led import winutil
from genshin_led.capture import ScreenCapture
from genshin_led.config import load_config
from genshin_led.detector import ElementDetector
from genshin_led.sharedmem import SharedFrameSource, wait_for_shm

DLL = r"D:\GenshinElementLed\HutaoPlugin\out\native\GenshinElementLedHook.dll"


def main():
    winutil.set_dpi_aware()
    cfg = load_config()
    host = subprocess.Popen([
        r"D:\GenshinElementLed\.venv\Scripts\python.exe", "-c",
        "import ctypes,time,sys; ctypes.windll.user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4)); "
        "ctypes.WinDLL(sys.argv[1]); time.sleep(60)", DLL,
    ])
    try:
        t0 = time.time()
        ok = wait_for_shm(timeout_s=8.0)
        print("wait_for_shm:", ok, f"({(time.time()-t0)*1000:.0f} ms)")
        src = SharedFrameSource()
        print("open:", src.open(), src.last_error)
        h = src.peek()
        print("header:", h)

        # 连续读 40 帧，统计 age / 帧率 / 撕裂
        ages = []
        seqs = []
        reads = 0
        ok_reads = 0
        t0 = time.perf_counter()
        while time.perf_counter() - t0 < 1.0:
            r = src.read()
            reads += 1
            if r is not None:
                frame, info = r
                ok_reads += 1
                ages.append(info["age_ms"])
                seqs.append(info["seq"])
            time.sleep(0.002)
        print(f"reads={reads} ok={ok_reads} torn={src.torn_count}")
        if ages:
            print(f"age_ms: min={min(ages)} mean={sum(ages)/len(ages):.1f} max={max(ages)}")
        if len(seqs) > 1:
            span = (seqs[-1] - seqs[0]) / max(1e-6, (time.perf_counter() - t0))
            print(f"seq rate ~{span:.1f} fps, unique seqs={len(set(seqs))}")

        # 与截屏 + detector 对比
        det = ElementDetector(min_score=cfg["min_score"])
        r = None
        for _ in range(40):
            r = src.read()
            if r is not None:
                break
            time.sleep(0.003)
        if r is None:
            print("no fresh frame from shm")
            return 1
        frame_shm, info = r
        t = time.perf_counter()
        d1 = det.detect(frame_shm.copy())
        print(f"detect(shm): {d1.layout} {d1.element} {d1.name} {d1.score:.3f} row={d1.active_row}  ({(time.perf_counter()-t)*1000:.1f} ms)")

        win = winutil.find_game_window(cfg["game_processes"])
        print("win:", win)
        if win:
            cap = ScreenCapture()
            t = time.perf_counter()
            for _ in range(5):
                f2 = cap.grab(win)
            print(f"mss full avg: {(time.perf_counter()-t)/5*1000:.1f} ms  shape={f2.shape}")
            # mss 只截右侧窄条
            x0, sw = info["x0"], info["strip_w"]
            strip_rect = {"left": win["left"] + x0, "top": win["top"], "width": sw, "height": win["height"]}
            t = time.perf_counter()
            for _ in range(5):
                f3 = cap.grab(strip_rect)
            print(f"mss strip avg: {(time.perf_counter()-t)/5*1000:.1f} ms  shape={f3.shape}")
            cap.close()
            d2 = det.detect(f2)
            print(f"detect(mss): {d2.layout} {d2.element} {d2.name} {d2.score:.3f} row={d2.active_row}")

            # 校验像素一致性（右侧窄条区域）
            a = frame_shm[:, x0:x0 + sw, :].astype(np.int16)
            b = f2[:, x0:x0 + sw, :].astype(np.int16)
            if a.shape == b.shape:
                diff = np.abs(a - b)
                print(f"strip diff vs mss: mean={diff.mean():.2f} p99={np.percentile(diff, 99):.0f} (动态画面/新帧差异属正常)")
            else:
                print("shape mismatch", a.shape, b.shape)

        # 测量纯读取 + 检测耗时
        t = time.perf_counter()
        n = 10
        for _ in range(n):
            r = src.read()
            if r:
                det.detect(r[0])
        print(f"read+detect avg: {(time.perf_counter()-t)/n*1000:.1f} ms")
        src.close()
        return 0
    finally:
        host.terminate()
        try:
            host.wait(timeout=3)
        except Exception:
            host.kill()


if __name__ == "__main__":
    raise SystemExit(main())