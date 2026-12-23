# -*- coding: utf-8 -*-
"""DualSense 灯条控制（hidapi 直写 HID 输出报告，不依赖 DS4Windows / DSX）。

协议参考（与 pydualsense 0.7.5 的输出报告布局一致，CRC 已用其 checksum.compute 交叉核对）：
  USB : report id 0x02，整包 64 字节
  BT  : report id 0x31，整包 78 字节，最后 4 字节是 seed=0xEADA2D49 的 CRC32
公共字段（以 USB 偏移为例）：
  [1]=0x00 valid_flag0（必须为 0！它管震动/触觉/音频字段是否生效；设为 0xFF 会让我们这份
         只带灯条数据的报告把震动电机清零，导致游戏偶尔「丢震动」）
  [2]=0x57 valid_flag1（灯条/玩家灯等控制位）
  [39]=0x03 valid_flag2（玩家灯亮度 + 灯条控制）
  [43]=玩家灯亮度（0 高 / 1 中 / 2 低）, [44]=玩家灯图案（0x04=1号灯）
  [45,46,47]=灯条 R,G,B
"""
from __future__ import annotations

import logging
import time
import zlib

import hid

VENDOR_ID = 0x054C
PRODUCT_ID = 0x0CE6  # DualSense（不含 Edge 0x0DF2）

log = logging.getLogger(__name__)

_BRIGHTNESS = {"high": 0x00, "medium": 0x01, "low": 0x02}


def _clamp8(v) -> int:
    return max(0, min(255, int(round(v))))


def _bt_crc(buf: bytearray) -> int:
    # 等价于 pydualsense.checksum.compute(buf)（已核对结果一致）
    return zlib.crc32(bytes(buf[:74]), 0xEADA2D49) & 0xFFFFFFFF


class DualSenseLED:
    def __init__(self, brightness: str = "high") -> None:
        self._brightness = _BRIGHTNESS.get(str(brightness).lower(), 0x00)
        self._dev = None
        self._conn: str | None = None
        self._last: tuple[int, int, int] | None = None

    # ---------- 底层 ----------
    def _build_report(self, r: int, g: int, b: int, conn: str) -> bytes:
        if conn == "usb":
            buf = bytearray(64)
            buf[0] = 0x02
            buf[1] = 0x00  # valid_flag0=0：不动震动/触觉/音频字段，避免打断游戏震动
            buf[2] = 0x57
            buf[39] = 0x03
            buf[43] = self._brightness
            buf[44] = 0x04
            buf[45], buf[46], buf[47] = r, g, b
            return bytes(buf)
        buf = bytearray(78)
        buf[0] = 0x31
        buf[1] = 0x02
        buf[2] = 0x00  # valid_flag0=0：不动震动（BT 公共区从 buf[2] 开始）
        buf[3] = 0x57
        buf[40] = 0x03
        buf[43] = 0x00  # pulse options = off
        buf[44] = self._brightness
        buf[45] = 0x04
        buf[46], buf[47], buf[48] = r, g, b
        crc = _bt_crc(buf)
        buf[74:78] = crc.to_bytes(4, "little")
        return bytes(buf)

    def _open(self) -> None:
        devs = hid.enumerate(VENDOR_ID, PRODUCT_ID)
        # 只挑游戏手柄 HID 接口（usage_page=1, usage=5），灯条输出报告在这个接口上
        cands = [d for d in devs if d.get("usage_page") == 1 and d.get("usage") == 5]
        if not cands:
            raise ConnectionError("未找到 DualSense（请确认手柄已用 USB 或蓝牙连上电脑）")
        last_err: Exception | None = None
        for info in cands:
            dev = hid.device()
            try:
                dev.open_path(info["path"])
            except Exception as e:  # 设备被其他程序独占等
                last_err = e
                continue
            for conn in ("usb", "bt"):
                try:
                    dev.write(self._build_report(0, 0, 0, conn))
                except Exception as e:
                    last_err = e
                    continue
                self._dev, self._conn, self._last = dev, conn, (0, 0, 0)
                log.info("DualSense 已连接（%s 模式）", conn.upper())
                return
            try:
                dev.close()
            except Exception:
                pass
        raise ConnectionError(f"无法向 DualSense 写入灯条数据：{last_err}")

    def _close_dev(self) -> None:
        if self._dev is not None:
            try:
                self._dev.close()
            except Exception:
                pass
        self._dev = None
        self._conn = None
        self._last = None

    # ---------- 对外 ----------
    @property
    def connected(self) -> bool:
        return self._dev is not None

    @property
    def connection(self) -> str | None:
        return self._conn

    def set_color(self, r, g, b, force: bool = False) -> bool:
        """设置灯条颜色。返回是否真的发生了写入；没连手柄时尝试重连并抛 ConnectionError。"""
        color = (_clamp8(r), _clamp8(g), _clamp8(b))
        if not force and self._dev is not None and color == self._last:
            return False
        if self._dev is None:
            self._open()
        try:
            self._dev.write(self._build_report(*color, self._conn))
            self._last = color
            return True
        except Exception as e:
            self._close_dev()
            raise ConnectionError(f"写入 DualSense 失败：{e}") from e

    def close(self) -> None:
        self._close_dev()

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()