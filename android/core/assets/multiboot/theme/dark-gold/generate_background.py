#!/usr/bin/env python3
"""Generate the text-free dark-gold artwork for the Ventoy GRUB theme."""
from math import hypot
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).parent
ICONS = ROOT / "icons"
WIDTH, HEIGHT = 1024, 768
GOLD = (224, 180, 74)
BRIGHT = (255, 220, 127)


def make_background():
    image = Image.new("RGB", (WIDTH, HEIGHT))
    pixels = image.load()
    for y in range(HEIGHT):
        vertical = y / (HEIGHT - 1)
        for x in range(WIDTH):
            distance = hypot((x - 812) / 1.15, (y - 316) / 1.0)
            glow = max(0.0, 1.0 - distance / 690) ** 2
            t = vertical * 0.34 + glow * 0.19
            pixels[x, y] = (int(7 + 16 * t), int(9 + 10 * t), int(13 + 3 * t))

    layer = Image.new("RGBA", (WIDTH, HEIGHT), (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)

    # Quiet concentric arcs and rails frame the menu without competing with ISO names.
    for x in (56, 72, 88, 936, 952, 968):
        draw.line((x, 72, x, 694), fill=(198, 157, 67, 22 if x not in (72, 952) else 45), width=1)
    for radius in (124, 164, 204):
        draw.arc((814 - radius, 292 - radius, 814 + radius, 292 + radius),
                 start=204, end=336, fill=(205, 164, 77, 28), width=2)

    draw.rounded_rectangle((38, 34, 986, 734), radius=20,
                           outline=(198, 157, 67, 120), width=2)
    draw.line((72, 50, 952, 50), fill=(227, 186, 92, 145), width=2)
    draw.line((72, 52, 280, 52), fill=(255, 220, 127, 110), width=1)
    draw.rounded_rectangle((82, 184, 942, 610), radius=18,
                           fill=(6, 8, 12, 204), outline=(164, 126, 45, 174), width=2)
    draw.line((104, 197, 920, 197), fill=(203, 161, 71, 95), width=1)
    draw.line((104, 596, 920, 596), fill=(203, 161, 71, 56), width=1)

    # Small blue/yellow accent: the bitmap contains no text; GRUB renders exact labels.
    draw.rounded_rectangle((72, 666, 96, 686), radius=3, fill=(9, 13, 18, 190),
                           outline=(190, 149, 57, 120), width=1)
    draw.rectangle((77, 671, 91, 675), fill=(40, 112, 202, 235))
    draw.rectangle((77, 676, 91, 681), fill=(241, 199, 57, 235))

    image = Image.alpha_composite(image.convert("RGBA"), layer).convert("RGB")
    image.save(ROOT / "background.png", format="PNG", optimize=True)


def make_slice_set(prefix, fill, border, inner=None):
    tile = Image.new("RGBA", (48, 48), (0, 0, 0, 0))
    draw = ImageDraw.Draw(tile)
    draw.rounded_rectangle((1, 1, 46, 46), radius=12, fill=fill, outline=border, width=2)
    if inner is not None:
        draw.rounded_rectangle((4, 4, 43, 43), radius=9, outline=inner, width=1)
    positions = {"nw": (0, 0), "n": (16, 0), "ne": (32, 0),
                 "w": (0, 16), "c": (16, 16), "e": (32, 16),
                 "sw": (0, 32), "s": (16, 32), "se": (32, 32)}
    for name, (x, y) in positions.items():
        tile.crop((x, y, x + 16, y + 16)).save(ROOT / f"{prefix}_{name}.png", optimize=True)


def make_icons():
    ICONS.mkdir(parents=True, exist_ok=True)

    image = Image.new("RGBA", (48, 48), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.ellipse((5, 5, 43, 43), outline=BRIGHT, width=3)
    draw.ellipse((12, 12, 36, 36), outline=GOLD, width=2)
    draw.ellipse((20, 20, 28, 28), fill=BRIGHT)
    draw.line((26, 7, 26, 20), fill=GOLD, width=2)
    image.save(ICONS / "vtoyiso.png", optimize=True)

    image = Image.new("RGBA", (48, 48), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((8, 4, 40, 44), radius=4, outline=BRIGHT, width=3)
    draw.line((29, 5, 29, 15, 39, 15), fill=GOLD, width=2)
    for left, top in ((14, 21), (26, 21), (14, 31), (26, 31)):
        draw.rounded_rectangle((left, top, left + 6, top + 6), radius=1,
                               fill=(224, 180, 74, 190))
    image.save(ICONS / "vtoywim.png", optimize=True)

    image = Image.new("RGBA", (48, 48), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((12, 12, 36, 36), radius=4, outline=BRIGHT, width=3)
    for x in (17, 24, 31):
        draw.line((x, 5, x, 12), fill=GOLD, width=2)
        draw.line((x, 36, x, 43), fill=GOLD, width=2)
    for y in (17, 24, 31):
        draw.line((5, y, 12, y), fill=GOLD, width=2)
        draw.line((36, y, 43, y), fill=GOLD, width=2)
    draw.ellipse((20, 20, 28, 28), fill=GOLD)
    image.save(ICONS / "vtoyefi.png", optimize=True)


if __name__ == "__main__":
    make_background()
    make_slice_set("item", (15, 17, 19, 210), (130, 101, 44, 170))
    make_slice_set("selected", (232, 184, 69, 247), (255, 226, 145, 255), (255, 244, 205, 180))
    make_icons()
    print(f"wrote dark-gold GRUB artwork to {ROOT}")
