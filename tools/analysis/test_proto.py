# -*- coding: utf-8 -*-
"""协议自检：核对 dualsense.py 生成的 USB/BT 报告布局与 pydualsense 一致。"""
import sys
from pathlib import Path
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
from genshin_led.dualsense import DualSenseLED, _bt_crc
from pydualsense.checksum import compute as pd_compute

led = DualSenseLED("high")
u = led._build_report(255, 60, 20, "usb")
assert len(u) == 64 and u[0] == 0x02
assert (u[1], u[2], u[39], u[43], u[44], u[45], u[46], u[47]) == (0xFF, 0x57, 0x03, 0x00, 0x04, 255, 60, 20)
print("USB 64B OK:", u[:4].hex(), "| flag@39,43,44 =", u[39], u[43], u[44], "| RGB =", tuple(u[45:48]))

b = led._build_report(0, 110, 255, "bt")
assert len(b) == 78 and b[0] == 0x31
assert (b[1], b[2], b[3], b[40], b[44], b[45], b[46], b[47], b[48]) == (0x02, 0xFF, 0x57, 0x03, 0x00, 0x04, 0, 110, 255)
crc_mine = int.from_bytes(b[74:78], "little")
buf = bytearray(b); buf[74:78] = b"\x00\x00\x00\x00"
crc_pd = pd_compute(buf)
assert crc_mine == crc_pd == _bt_crc(bytearray(b[:74]) + bytearray(8))
print("BT 78B OK: crc =", hex(crc_mine), "== pydualsense:", hex(crc_pd))
# 亮度档位
for name, val in (("high", 0), ("medium", 1), ("low", 2)):
    r = DualSenseLED(name)._build_report(1, 2, 3, "usb")
    assert r[43] == val and r[39] == 0x03
print("brightness high/medium/low -> 0/1/2 OK")
print("PROTOCOL CHECK PASSED")