# -*- coding: utf-8 -*-
"""DualSense 灯条硬件测试：按元素颜色依次刷一遍，确认灯条受控。

用法（在 D:\\GenshinElementLed 下）：
  .venv\\Scripts\\python.exe tools\\test_led.py              # 依次刷 7 种元素色 + 白 + 灭，再恢复蓝色
  .venv\\Scripts\\python.exe tools\\test_led.py --color 255 0 0   # 只测试指定 RGB
  .venv\\Scripts\\python.exe tools\\test_led.py --hold 0.3 --cycles 2
"""
from __future__ import annotations

import argparse
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from genshin_led.config import load_config
from genshin_led.dualsense import DualSenseLED


def main() -> int:
    ap = argparse.ArgumentParser(description="DualSense 灯条测试")
    ap.add_argument("--color", nargs=3, type=int, metavar=("R", "G", "B"))
    ap.add_argument("--hold", type=float, default=0.6, help="每个颜色停留秒数")
    ap.add_argument("--cycles", type=int, default=1)
    args = ap.parse_args()

    cfg = load_config()
    colors = cfg["colors"]
    led = DualSenseLED(brightness=cfg["led_brightness"])
    try:
        if args.color:
            seq = [("test", args.color)]
        else:
            seq = [(k, v) for k, v in colors.items()]
        print("开始写灯条……")
        for ci in range(args.cycles):
            for k, rgb in seq:
                led.set_color(*rgb, force=True)
                extra = ""
                if not args.color:
                    extra = f"  (按键/灯条位置: 灯条应亮 {rgb})"
                print(f"  [{ci + 1}/{args.cycles}] {k:<8} RGB={tuple(rgb)}{extra}")
                time.sleep(args.hold)
        restore = cfg["restore_color_on_exit"]
        # 灯条拔掉时颜色由手柄自己保持，最后恢复默认蓝
        if not args.color:
            led.set_color(*restore, force=True)
            print(f"  恢复默认: RGB={tuple(restore)}")
        print(f"OK：DualSense 灯条写入正常（{led.connection.upper()} 模式）。")
        return 0
    except ConnectionError as e:
        print(f"[x] {e}")
        print("    请确认 DualSense 已连接（USB 线或蓝牙配对），然后重新运行本脚本。")
        return 1
    finally:
        led.close()


if __name__ == "__main__":
    raise SystemExit(main())