# -*- coding: utf-8 -*-
"""配置读写：config.json 不存在时自动生成默认配置。"""
from __future__ import annotations

import copy
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONFIG_PATH = ROOT / "config.json"

DEFAULT_CONFIG = {
    "_说明": "改完保存后重启工具生效。colors 为各元素 RGB 颜色；fade_ms 为换色渐变毫秒；min_score 为头像识别最低置信度(0~1)。",

    # 轮询间隔（毫秒）：越小反应越快，越吃 CPU；120ms 足够。
    "poll_interval_ms": 120,
    # 换色渐变时长（毫秒），0 = 立即切换
    "fade_ms": 250,
    # 头像匹配最低置信度（0~1），实测正确匹配约 0.85~0.99；识别不到时不会乱变色
    "min_score": 0.80,

    # 游戏进程名（用于定位游戏窗口的客户区）
    "game_processes": ["YuanShen.exe", "GenshinImpact.exe"],

    # 帧来源：
    #   "auto"   = 发现胡桃插件注入模块写的共享内存（帧新鲜）就直连，否则回退屏幕识别（默认）
    #   "memory" = 只用共享内存直连（没有就当作无游戏，不截屏）
    #   "screen" = 只用屏幕识别（旧行为）
    "frame_source": "auto",

    # 共享内存直连（胡桃插件 + GenshinElementLedHook.dll 注入到原神进程后由游戏进程写帧）
    "shared_memory": {
        "_说明": "poll_interval_ms 是直连模式下的主循环间隔（毫秒）：12~16 延迟最低；越大越省 CPU。",
        "name": "Local\\GenshinElementLed_Frame",
        "stale_ms": 800,
        "poll_interval_ms": 16,
    },

    # 游戏窗口消失（最小化/退出）后延迟多久关灯（秒）
    "no_game_grace_s": 4.0,
    # 检测到队伍栏但认不出角色（如旅行者/新角色未更新头像库）时，先保持原色多久再变 unknown 色（秒）
    "unknown_hold_s": 1.5,

    # 各元素灯条颜色（RGB 0~255）
    "colors": {
        "pyro": [255, 60, 20],
        "hydro": [30, 110, 255],
        "anemo": [0, 220, 170],
        "electro": [160, 70, 255],
        "dendro": [110, 205, 40],
        "cryo": [130, 220, 255],
        "geo": [255, 175, 30],
        "unknown": [190, 190, 200],
        "off": [0, 0, 0],
    },

    # 灯条亮度："high" / "medium" / "low"
    "led_brightness": "high",

    # 退出程序或关掉游戏后恢复的灯条颜色（DualSense 默认蓝）
    "restore_color_on_exit": [0, 0, 255],
}


def _deep_merge(base: dict, override: dict) -> dict:
    out = copy.deepcopy(base)
    for k, v in override.items():
        if isinstance(v, dict) and isinstance(out.get(k), dict):
            out[k] = _deep_merge(out[k], v)
        else:
            out[k] = v
    return out


def load_config(path: Path | None = None) -> dict:
    path = path or CONFIG_PATH
    if not path.exists():
        path.write_text(json.dumps(DEFAULT_CONFIG, ensure_ascii=False, indent=2), encoding="utf-8")
        return copy.deepcopy(DEFAULT_CONFIG)
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        if not isinstance(data, dict):
            raise ValueError("config.json 顶层必须是对象")
        return _deep_merge(DEFAULT_CONFIG, data)
    except Exception:
        # 配置损坏时不覆盖用户文件，直接用默认值
        return copy.deepcopy(DEFAULT_CONFIG)