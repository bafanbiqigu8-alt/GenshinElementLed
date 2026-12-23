# -*- coding: utf-8 -*-
"""校准/诊断工具：验证屏幕识别在「真实截图或实时游戏窗口」上的效果。

用法（在 D:\\GenshinElementLed 下）：
  .venv\\Scripts\\python.exe tools\\calibrate.py --file tmp\\hud_gf2.jpg
  .venv\\Scripts\\python.exe tools\\calibrate.py --exe            # 进游戏切到队伍界面后运行
  .venv\\Scripts\\python.exe tools\\calibrate.py --exe --loop 0.5
  .venv\\Scripts\\python.exe tools\\calibrate.py --exe --exe-path "D:\\...\\YuanShen.exe"

--exe 模式每次都会把最新截图和标注图写到 captures\\calibrate_latest.png / _debug.png，
切几个人物看打印出来的 element / score 是否稳定即可。按 Ctrl+C 退出。
"""
from __future__ import annotations

import argparse
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

import cv2
import numpy as np

from genshin_led import winutil
from genshin_led.capture import ScreenCapture
from genshin_led.config import load_config
from genshin_led.detector import ElementDetector, draw_debug


def imread_unicode(path: Path) -> np.ndarray | None:
    data = np.fromfile(str(path), dtype=np.uint8)
    if data.size == 0:
        return None
    return cv2.imdecode(data, cv2.IMREAD_COLOR)


def imwrite_unicode(path: Path, img: np.ndarray) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    ok, buf = cv2.imencode(path.suffix or ".png", img)
    if ok:
        buf.tofile(str(path))


def report(det, det_el, verbose=True) -> str:
    rows = " | ".join(f"{int(r['name_white'])}/{int(r['badge_white'])}" for r in det.rows)
    head = (f"layout={det.layout or '-'} active_row={det.active_row}  ->  element={det.element or 'unknown'} "
            f"name={det.name or '-'} score={det.score:.3f}")
    if verbose:
        lines = [f"  每行 名字白/编号白: {rows}"]
        for i, r in enumerate(det.rows):
            lines.append(f"    row{i+1}: name={r['name_white']:7.1f} badge={r['badge_white']:7.1f} "
                         f"banner={r['banner_diff']:6.1f} score={r['active_score']:8.1f}")
        if det_el.last_ranking:
            lines.append("  候选: " + ", ".join(
                f"{c['char']['name']}({c['char']['element']})={c['score']:.3f}" for c in det_el.last_ranking[:4]))
        lines.append("  " + head)
        return "\n".join(lines)
    return head


def run_files(paths: list[str], save_dir: Path, detector: ElementDetector) -> int:
    for p in paths:
        path = Path(p)
        frame = imread_unicode(path)
        if frame is None:
            print(f"[x] 读不到图片: {path}")
            continue
        det = detector.detect(frame)
        print(f"[file] {path.name}  ({frame.shape[1]}x{frame.shape[0]})")
        print(report(det, detector, verbose=True))
        dbg = draw_debug(frame, det)
        out_img = save_dir / f"{path.stem}_debug.png"
        out_raw = save_dir / f"{path.stem}.png"
        imwrite_unicode(out_img, dbg)
        imwrite_unicode(out_raw, frame)
        print(f"  已保存: {out_raw}\n          {out_img}")
    return 0


def run_exe(detector: ElementDetector, cfg: dict, exe_path: str | None, loop_s: float | None,
            save_dir: Path) -> int:
    winutil.set_dpi_aware()
    procs = cfg["game_processes"]
    if exe_path:
        procs = [Path(exe_path).name.lower()]
    cap = ScreenCapture()
    last_print = 0.0
    last_key = None
    print("等待原神窗口……（进游戏后切到队伍界面，1/2/3/4 切人观察输出；Ctrl+C 退出）")
    try:
        while True:
            win = winutil.find_game_window(procs)
            if win is None:
                if time.monotonic() - last_print > 1.0:
                    print(f"未找到窗口（进程名: {', '.join(procs)}）。若用其他启动器/进程名请加 --exe-path。")
                    last_print = time.monotonic()
                time.sleep(0.3)
                continue
            frame = cap.grab(win)
            det = detector.detect(frame)
            key = (det.active_row, det.element, det.name)
            now = time.monotonic()
            if key != last_key or now - last_print >= 1.0:
                print(f"[{time.strftime('%H:%M:%S')}] 窗口 {win['width']}x{win['height']} @({win['left']},{win['top']})")
                print(report(det, detector, verbose=True))
                last_key = key
                last_print = now
            if loop_s is None and det.element is not None:
                # 不带 --loop 时也会持续运行；连续 2 帧一致就存图并退出
                time.sleep(0.15)
                det2 = detector.detect(cap.grab(win))
                if det2.element == det.element:
                    imwrite_unicode(save_dir / "calibrate_latest.png", frame)
                    imwrite_unicode(save_dir / "calibrate_latest_debug.png", draw_debug(frame, det))
                    print(f"已保存: {save_dir / 'calibrate_latest.png'}\n        {save_dir / 'calibrate_latest_debug.png'}")
                    print("校准完成：识别正常。")
                    return 0
                continue
            if loop_s is not None:
                imwrite_unicode(save_dir / "calibrate_latest.png", frame)
                imwrite_unicode(save_dir / "calibrate_latest_debug.png", draw_debug(frame, det))
                time.sleep(max(0.05, loop_s))
            else:
                time.sleep(0.2)
    except KeyboardInterrupt:
        print("\n已退出校准。")
    finally:
        cap.close()
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description="原神 HUD 识别校准工具")
    ap.add_argument("--file", nargs="+", help="用截图文件测试（可多张）")
    ap.add_argument("--exe", action="store_true", help="实时从游戏窗口截图测试")
    ap.add_argument("--exe-path", help="游戏 exe 完整路径（默认按 config.json 的进程名找）")
    ap.add_argument("--loop", type=float, default=None, metavar="秒",
                    help="--exe 持续轮询，每隔 N 秒截一张并保存最新截图（配合游戏里切人观察）")
    ap.add_argument("--save-dir", default=str(ROOT / "captures"))
    args = ap.parse_args()

    cfg = load_config()
    detector = ElementDetector(min_score=cfg["min_score"])
    save_dir = Path(args.save_dir)

    if args.file:
        return run_files(args.file, save_dir, detector)
    if args.exe:
        return run_exe(detector, cfg, args.exe_path, args.loop, save_dir)
    ap.print_help()
    return 1


if __name__ == "__main__":
    raise SystemExit(main())