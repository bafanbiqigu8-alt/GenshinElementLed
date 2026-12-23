# -*- coding: utf-8 -*-
"""屏幕抓取（mss / DXGI 桌面复制），输出 BGR numpy 数组。"""
from __future__ import annotations

import mss
import numpy as np


class ScreenCapture:
    def __init__(self) -> None:
        # 注意：mss 实例必须在实际调用截屏的线程里创建/使用
        self._sct = mss.mss()

    def grab(self, rect: dict) -> np.ndarray:
        """截取 rect={"left","top","width","height"}，返回 (H, W, 3) BGR uint8。"""
        shot = self._sct.grab({
            "left": int(rect["left"]), "top": int(rect["top"]),
            "width": int(rect["width"]), "height": int(rect["height"]),
        })
        arr = np.asarray(shot)  # BGRA
        return arr[:, :, :3].copy()

    def close(self) -> None:
        try:
            self._sct.close()
        except Exception:
            pass