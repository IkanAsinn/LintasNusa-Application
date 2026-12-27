"""Paints what is printed or shown inside the cars into godot/assets/car/cabin.webp:
symbols on switches, the marks of the gear lever, figures, and the pictures on
the screens. All of it is our own. Alpha is what covers the part below.

    python tools/assets/cabin_print.py
"""

import pathlib

import numpy as np
from PIL import Image, ImageDraw, ImageFont

OUT = pathlib.Path(__file__).resolve().parents[2] / "godot/assets/car/cabin.webp"
SHEET = 2048
CELL = 128
FONTS = "/usr/share/fonts/truetype/dejavu/DejaVuSans"

# Where things are, in pixels: left, top, right, bottom.
TABLET = (0, 0, 1024, 614)
RADIO = (1024, 0, 2048, 384)
GATE = (1024, 384, 1152, 896)
FIGURES = (1152, 384, 2048, 512)
PATTERN = (1152, 512, 1408, 768)
EMBLEM = (1408, 512, 1664, 768)
AIRBAG = (1664, 512, 2048, 608)
CLIMATE = (1664, 640, 1920, 896)
ICONS = (0, 1024)
NAMES = [
    "hazard", "ac", "recirculate", "front_heat", "rear_heat", "fan", "face", "feet",
    "lamp", "fog", "level", "stability", "window", "lock", "unlock", "mirror",
    "volume_up", "volume_down", "next", "previous", "phone", "voice", "cruise", "menu",
    "belt", "power", "usb", "dome", "seat", "horn", "park", "up",
]


def font(size, bold=True):
    return ImageFont.truetype(FONTS + ("-Bold.ttf" if bold else ".ttf"), size)


def icon(name):
    """White lines on nothing, 128 pixels wide, drawn at four times that."""
    s = CELL * 4
    im = Image.new("L", (s, s))
    d = ImageDraw.Draw(im)
    w = 30
    p = lambda *v: [x * s / 100 for x in v]
    line = lambda *v, width=w: d.line(p(*v), fill=255, width=width, joint="curve")
    text = lambda t, size=190, at=(50, 50): d.text(p(*at), t, font=font(size), fill=255, anchor="mm")
    arc = lambda box, a, b, width=w: d.arc(p(*box), a, b, fill=255, width=width)

    def arrow(x, y, dx, dy, size=11):
        d.polygon(p(x + dx * size, y + dy * size, x - dy * size * 0.8, y + dx * size * 0.8, x + dy * size * 0.8, y - dx * size * 0.8), fill=255)

    def heat(x0):
        for x in (x0, x0 + 14, x0 + 28):
            line(x, 74, x + 5, 64, x - 4, 54, x + 3, 42, width=20)
            arrow(x + 3, 38, 0, -1, 8)

    def seated(x=40):
        d.ellipse(p(x - 7, 20, x + 7, 34), fill=255)
        line(x, 40, x + 4, 66, x + 26, 68, x + 30, 84, width=44)

    if name == "hazard":
        d.polygon(p(50, 16, 88, 82, 12, 82), outline=255, width=w)
        d.polygon(p(50, 38, 69, 71, 31, 71), outline=255, width=w)
    elif name == "ac":
        text("A/C")
    elif name == "recirculate":
        line(12, 66, 20, 46, 34, 34, 66, 34, 80, 46, 88, 66, 12, 66)
        arc((34, 40, 66, 64), 30, 300, 22)
        arrow(62, 48, 0.4, 0.9, 8)
    elif name == "front_heat":
        d.polygon(p(14, 80, 26, 24, 74, 24, 86, 80), outline=255, width=24)
        heat(36)
    elif name == "rear_heat":
        d.rectangle(p(14, 24, 86, 82), outline=255, width=24)
        heat(36)
    elif name == "fan":
        for a in range(4):
            c, q = np.cos(a * np.pi / 2 + 0.5), np.sin(a * np.pi / 2 + 0.5)
            x, y = 50 + 21 * c, 50 + 21 * q
            d.ellipse(p(x - 14, y - 14, x + 14, y + 14), fill=255)
        d.ellipse(p(42, 42, 58, 58), fill=0)
        d.ellipse(p(46, 46, 54, 54), fill=255)
    elif name in ("face", "feet"):
        seated(52)
        y = 34 if name == "face" else 80
        line(14, y, 30, y, width=24)
        arrow(30, y, 1, 0)
    elif name in ("lamp", "fog"):
        d.chord(p(40, 24, 84, 76), -90, 90, fill=255)
        for i, y in enumerate((30, 43, 57, 70)):
            line(14, y + 4, 44, y, width=22)
        if name == "fog":
            line(28, 22, 24, 40, 32, 56, 26, 78, width=18)
    elif name == "level":
        d.chord(p(44, 24, 88, 76), -90, 90, outline=255, width=24)
        line(26, 34, 26, 66, width=22)
        arrow(26, 32, 0, -1, 9)
        arrow(26, 68, 0, 1, 9)
    elif name == "stability":
        line(28, 34, 34, 22, 66, 22, 72, 34)
        d.rounded_rectangle(p(22, 34, 78, 52), 20, fill=255)
        line(32, 60, 40, 70, 30, 80, 38, 90, width=20)
        line(66, 60, 74, 70, 64, 80, 72, 90, width=20)
    elif name == "window":
        d.polygon(p(16, 74, 16, 46, 38, 24, 84, 24, 84, 74), outline=255, width=26)
        line(50, 36, 50, 62, width=22)
        arrow(50, 36, 0, -1, 8)
        arrow(50, 62, 0, 1, 8)
    elif name in ("lock", "unlock"):
        d.rounded_rectangle(p(26, 46, 74, 84), 24, fill=255)
        x = 0 if name == "lock" else 22
        arc((34 + x, 18, 66 + x, 60), 180, 360)
        line(34 + x, 38, 34 + x, 50)
    elif name == "mirror":
        d.rounded_rectangle(p(26, 26, 86, 66), 60, outline=255, width=26)
        line(26, 60, 14, 78)
    elif name.startswith("volume"):
        d.polygon(p(12, 40, 26, 40, 44, 24, 44, 76, 26, 60, 12, 60), fill=255)
        line(58, 50, 88, 50)
        if name == "volume_up":
            line(73, 35, 73, 65)
    elif name in ("next", "previous"):
        k = 1 if name == "next" else -1
        for x in (38, 62):
            d.polygon(p(x - 12 * k, 28, x + 12 * k, 50, x - 12 * k, 72), fill=255)
        line(50 + 28 * k, 28, 50 + 28 * k, 72, width=26)
    elif name == "phone":
        arc((22, 20, 92, 90), 100, 170, 60)
        d.ellipse(p(18, 28, 38, 48), fill=255)
        d.ellipse(p(50, 66, 72, 86), fill=255)
    elif name == "voice":
        d.rounded_rectangle(p(40, 16, 60, 56), 50, fill=255)
        arc((28, 28, 72, 70), 0, 180, 24)
        line(50, 70, 50, 86, width=24)
    elif name == "cruise":
        arc((16, 22, 84, 90), 150, 390)
        line(50, 58, 68, 38)
        arrow(20, 24, 1, 0.4, 10)
    elif name == "menu":
        for y in (32, 50, 68):
            line(22, y, 78, y, width=26)
    elif name == "belt":
        d.ellipse(p(41, 14, 59, 32), fill=255)
        d.rounded_rectangle(p(32, 38, 68, 86), 60, outline=255, width=26)
        line(36, 44, 66, 80, width=26)
    elif name == "power":
        arc((22, 24, 78, 80), -55, 235)
        line(50, 16, 50, 48)
    elif name == "usb":
        text("USB", 170)
    elif name == "dome":
        d.chord(p(24, 14, 76, 62), 0, 180, outline=255, width=26)
        for x in (30, 50, 70):
            line(x, 66, x + (x - 50) * 0.3, 84, width=22)
    elif name == "seat":
        seated(40)
    elif name == "horn":
        d.polygon(p(20, 42, 40, 42, 74, 22, 74, 78, 40, 58, 20, 58), fill=255)
        line(84, 34, 84, 66, width=22)
    elif name == "park":
        d.ellipse(p(20, 20, 80, 80), outline=255, width=26)
        text("P", 200)
        arc((8, 12, 92, 88), 125, 235, 24)
        arc((8, 12, 92, 88), -55, 55, 24)
    elif name == "up":
        d.polygon(p(50, 26, 80, 66, 20, 66), fill=255)
    return im.resize((CELL, CELL), Image.LANCZOS)


def put(sheet, area, picture):
    sheet.paste(picture.resize((area[2] - area[0], area[3] - area[1]), Image.LANCZOS), area[:2])


def white(mask):
    full = Image.new("L", mask.size, 255)
    return Image.merge("RGBA", (full, full, full, mask))


def tablet():
    """Navigation on the left, radio and air on the right. The clock is drawn by
    the shader into the empty place at the top."""
    im = Image.new("RGB", (1024, 614), (9, 12, 18))
    d = ImageDraw.Draw(im)
    # A map of nowhere.
    rng = np.random.default_rng(4)
    d.rectangle((0, 64, 600, 540), fill=(22, 30, 38))
    d.polygon([(0, 64), (190, 64), (150, 190), (60, 260), (0, 250)], fill=(18, 52, 78))
    for _ in range(26):
        x, y = rng.integers(0, 600), rng.integers(64, 540)
        w, h = rng.integers(16, 60, 2)
        if x > 200 or y > 280:
            d.rectangle((x, y, min(x + w, 600), min(y + h, 540)), fill=(28, 38, 47))
    for points, color, width in (
        ([(0, 420), (180, 400), (320, 300), (600, 280)], (62, 76, 90), 14),
        ([(250, 64), (300, 180), (320, 300), (300, 540)], (62, 76, 90), 14),
        ([(420, 540), (440, 400), (500, 285), (520, 64)], (48, 60, 72), 9),
        ([(120, 540), (170, 400), (230, 200), (290, 160)], (48, 60, 72), 9),
        ([(300, 540), (322, 420), (320, 300), (450, 288), (505, 220), (520, 64)], (36, 140, 255), 16),
    ):
        d.line(points, fill=color, width=width, joint="curve")
    d.polygon([(300, 452), (328, 516), (302, 500), (276, 516)], fill=(255, 255, 255))
    d.rounded_rectangle((18, 82, 250, 170), 16, fill=(12, 92, 60))
    d.line([(52, 150), (52, 118), (84, 118)], fill="white", width=9)
    d.polygon([(80, 102), (104, 118), (80, 134)], fill="white")
    d.text((124, 126), "350 m", font=font(34), fill="white", anchor="lm")
    # Radio.
    d.rounded_rectangle((620, 78, 1006, 330), 22, fill=(20, 26, 36))
    d.text((646, 112), "FM 2", font=font(24), fill=(110, 170, 230), anchor="lm")
    d.text((646, 172), "101.4", font=font(66), fill="white", anchor="lm")
    d.text((646, 228), "Radio Nusa", font=font(30, False), fill=(190, 200, 212), anchor="lm")
    for i, h in enumerate(rng.integers(8, 62, 24)):
        d.rectangle((646 + i * 14, 312 - h, 655 + i * 14, 312), fill=(40, 120 + i * 4, 230))
    # Air.
    d.rounded_rectangle((620, 346, 1006, 540), 22, fill=(20, 26, 36))
    d.text((646, 380), "AC", font=font(24), fill=(110, 170, 230), anchor="lm")
    d.text((646, 450), "22.5°", font=font(66), fill="white", anchor="lm")
    for i in range(6):
        d.rounded_rectangle((882 + i * 18, 500 - 14 - i * 9, 893 + i * 18, 500), 3, fill=(80, 200, 255) if i < 3 else (50, 60, 74))
    # Bars above and below.
    d.text((24, 32), "Lintas Nusa", font=font(26, False), fill=(150, 162, 176), anchor="lm")
    for i, name in enumerate(("menu", "lamp", "phone", "volume_up", "mirror", "power")):
        ink = icon(name).resize((52, 52), Image.LANCZOS)
        im.paste(Image.new("RGB", (52, 52), (170, 184, 200)), (60 + i * 168, 552), ink)
    return im.convert("RGBA")


def radio():
    """Front of a plain radio: a green display, the clock is drawn by the shader."""
    im = Image.new("RGB", (1024, 384), (5, 12, 10))
    d = ImageDraw.Draw(im)
    green = (70, 235, 180)
    d.text((40, 60), "FM1", font=font(52), fill=green, anchor="lm")
    d.text((200, 60), "ST", font=font(38), fill=(40, 130, 100), anchor="lm")
    d.text((40, 220), "101.4", font=font(170), fill=green, anchor="lm")
    d.text((640, 268), "MHz", font=font(60), fill=green, anchor="lm")
    for i in range(12):
        d.rectangle((40 + i * 40, 330, 68 + i * 40, 356), fill=green if i < 7 else (18, 60, 46))
    return im.convert("RGBA")


def figures():
    """0 to 9, colon, P R N D and a bar, each 64 wide on 128."""
    im = Image.new("L", (896, 128))
    d = ImageDraw.Draw(im)
    for i, t in enumerate("0123456789:PRN"):
        d.text((i * 64 + 32, 64), t, font=font(92 if t != ":" else 80), fill=255, anchor="mm")
    return white(im)


def gate():
    im = Image.new("L", (128, 512))
    d = ImageDraw.Draw(im)
    for i, t in enumerate("PRND2"):
        d.text((64, 56 + i * 100), t, font=font(76), fill=255, anchor="mm")
    return white(im)


def pattern():
    """The way of the gear lever, on its knob."""
    im = Image.new("L", (512, 512))
    d = ImageDraw.Draw(im)
    f = font(92)
    xs = (140, 256, 372)
    for x in xs:
        d.line((x, 190, x, 322), fill=255, width=18)
    d.line((140, 256, 372, 256), fill=255, width=18)
    for t, x, y in (("1", 0, 134), ("2", 0, 378), ("3", 1, 134), ("4", 1, 378), ("5", 2, 134), ("R", 2, 378)):
        d.text((xs[x], y), t, font=f, fill=255, anchor="mm")
    d.ellipse((24, 24, 488, 488), outline=255, width=10)
    return white(im.resize((256, 256), Image.LANCZOS))


def emblem():
    """Our own mark: a road between two hills."""
    im = Image.new("L", (512, 512))
    d = ImageDraw.Draw(im)
    d.ellipse((14, 14, 498, 498), outline=255, width=34)
    d.polygon([(256, 118), (424, 352), (312, 352), (268, 230), (244, 230), (200, 352), (88, 352)], fill=255)
    d.line((256, 262, 256, 296), fill=255, width=14)
    d.line((256, 318, 256, 356), fill=255, width=18)
    return white(im.resize((256, 256), Image.LANCZOS))


def airbag():
    im = Image.new("L", (384, 96))
    ImageDraw.Draw(im).text((192, 48), "AIRBAG", font=font(64), fill=255, anchor="mm")
    return white(im)


def climate():
    """Ring of marks around a knob, from cold to hot."""
    im = Image.new("RGBA", (512, 512))
    d = ImageDraw.Draw(im)
    for i in range(13):
        a = np.radians(225 - 270 * i / 12)
        c, s = np.cos(a), -np.sin(a)
        long = 34 if i % 3 == 0 else 20
        t = i / 12
        color = (int(70 + 185 * t), int(140 - 60 * t), int(255 - 200 * t), 255)
        d.line((256 + c * (242 - long), 256 + s * (242 - long), 256 + c * 242, 256 + s * 242), fill=color, width=16)
    return im.resize((256, 256), Image.LANCZOS)


def area_of(name):
    i = NAMES.index(name)
    x, y = ICONS[0] + i % 16 * CELL, ICONS[1] + i // 16 * CELL
    return (x, y, x + CELL, y + CELL)


def main():
    sheet = Image.new("RGBA", (SHEET, SHEET // 2 + 2 * CELL))
    for area, picture in ((TABLET, tablet()), (RADIO, radio()), (GATE, gate()), (FIGURES, figures()), (PATTERN, pattern()), (EMBLEM, emblem()), (AIRBAG, airbag()), (CLIMATE, climate())):
        put(sheet, area, picture)
    for name in NAMES:
        put(sheet, area_of(name), white(icon(name)))
    sheet.save(OUT, quality=88, alpha_quality=95, exact=True)
    print(OUT.name, OUT.stat().st_size // 1024, "KB", sheet.size)


if __name__ == "__main__":
    main()
