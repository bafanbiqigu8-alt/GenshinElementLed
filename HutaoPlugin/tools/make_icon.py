# -*- coding: utf-8 -*-
"""生成胡桃插件图标 icon.png（256x256）。"""
from pathlib import Path
from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "icon.png"
ELEMENT_COLORS = [
    (255, 60, 20),    # 火
    (30, 110, 255),   # 水
    (0, 220, 170),    # 风
    (160, 70, 255),   # 雷
    (110, 205, 40),   # 草
    (130, 220, 255),  # 冰
    (255, 175, 30),   # 岩
]


def main():
    S = 256
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    # 圆角深色底
    d.rounded_rectangle((8, 8, S - 8, S - 8), radius=56, fill=(22, 26, 38, 255))
    # 外圈：7 个元素色圆点 + 轨道
    cx, cy, R = S // 2, S // 2, 82
    d.ellipse((cx - R, cy - R, cx + R, cy + R), outline=(70, 78, 100, 255), width=6)
    import math
    for i, c in enumerate(ELEMENT_COLORS):
        a = -math.pi / 2 + i * 2 * math.pi / len(ELEMENT_COLORS)
        px, py = cx + R * math.cos(a), cy + R * math.sin(a)
        r = 17
        d.ellipse((px - r, py - r, px + r, py + r), fill=c + (255,))
    # 中心：手柄灯条抽象（一条彩色光带）
    d.rounded_rectangle((cx - 52, cy - 14, cx + 52, cy + 14), radius=14, fill=(240, 244, 255, 255))
    d.rounded_rectangle((cx - 34, cy - 6, cx + 34, cy + 6), radius=6, fill=(30, 110, 255, 255))
    d.rounded_rectangle((cx + 2, cy - 6, cx + 34, cy + 6), radius=6, fill=(255, 175, 30, 255))
    img.save(OUT)
    print("saved", OUT, img.size)


if __name__ == "__main__":
    main()