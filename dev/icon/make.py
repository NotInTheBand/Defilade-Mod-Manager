"""Makes every file in src-tauri/icons. Run it from anywhere: python dev/icon/make.py (needs Pillow).

Large icons are picture.png, cut out of the Nexus Mods main picture. Below 64 pixels that turns
to mush, so those are a simpler drawing of it: a tank on sand, with a blue and a grey layer.
Don't use `tauri icon`, which would shrink the picture for the small ones too.
"""
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).parent
ICONS = HERE.parents[1] / "src-tauri" / "icons"


def drawing(size):
    """The simple version, laid out on a grid of 32 by 32."""
    scale = 32
    big = Image.new("RGBA", (32 * scale, 32 * scale))
    draw = ImageDraw.Draw(big)

    def shape(color, *points):
        draw.polygon([(x * scale, y * scale) for x, y in points], color)

    def layer(y, top, left, right):
        shape(left, (1, y), (16, y + 7), (16, y + 11), (1, y + 4))
        shape(right, (16, y + 7), (31, y), (31, y + 4), (16, y + 11))
        shape(top, (1, y), (16, y - 7), (31, y), (16, y + 7))

    layer(20, (128, 132, 142), (128, 132, 142), (96, 100, 110))
    layer(14, (104, 172, 255), (84, 156, 255), (46, 112, 208))
    layer(8, (236, 190, 124), (206, 148, 80), (164, 108, 54))
    tank = (56, 60, 34)
    shape(tank, (7, 10), (7, 7), (9, 5), (11, 5), (11, 3), (15, 3), (15, 5), (17, 5), (19, 7), (28, 7), (28, 9), (19, 9), (17, 11), (8, 11))
    return big.resize((size, size), Image.Resampling.BOX)


def icon(size):
    if size < 64:
        return drawing(size)
    return Image.open(HERE / "picture.png").resize((size, size), Image.Resampling.LANCZOS)


def main():
    for path in ICONS.glob("*.png"):
        icon(Image.open(path).width).save(path, optimize=True)
    sizes = [256, 64, 48, 32, 24, 16]
    first, *rest = map(icon, sizes)
    first.save(ICONS / "icon.ico", sizes=[(size, size) for size in sizes], append_images=rest)
    first, *rest = map(icon, [1024, 512, 256, 128, 64, 32, 16])
    first.save(ICONS / "icon.icns", append_images=rest)


if __name__ == "__main__":
    main()
