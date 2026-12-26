"""This port's own drawings, in place of textures the original made from Minecraft's. Needs Pillow.

Digits are shades from 0, the darkest, to 7, the lightest; a dot is clear.
"""
from PIL import Image

INGOT = """
................
................
................
................
.........110....
.......1155510..
.....1155555570.
...115555557730.
.11555555773320.
.14755577333220.
.1444773333220..
.144443333220...
.0344433220.....
..00343220......
....00000.......
................
"""
NUGGET = """
................
................
................
................
..........10....
........1150....
......116530....
.....1676530....
.....1765420....
.....155320.....
......0000......
................
................
................
................
................
"""
STAR = """
.......00.......
.......70.......
..00..0760..00..
..0600675006300.
...06505605530..
....065665530...
..00055775000...
0067667777654300
0056667777643200
..00045664000...
....055445420...
...05404504420..
..0400454004200.
..00..0430..00..
.......30.......
.......00.......
"""


def rows(text):
    return text.split()


def plate():
    """A pressed metal panel: a bevel, a sheen across it and a bolt in each corner."""
    shades = []
    for y in range(16):
        for x in range(16):
            if y == 0 or x == 0:
                shade = 1 if x == 15 or y == 15 else 3
            elif x == 15 or y == 15:
                shade = 0
            else:
                band = (x + y) % 22
                shade = 6 if band in (9, 10) else 5 if band in (6, 7, 8, 13) else 4
                if (x * 5 + y * 3) % 11 == 0:
                    shade -= 1
            if (x in (2, 13)) and (y in (2, 13)):
                shade = 7
            elif (x in (3, 14)) and (y in (3, 14)):
                shade = 2
            shades.append(shade)
    return shades


PLATE = plate()


def luminance(pixel):
    return pixel[0] * 0.3 + pixel[1] * 0.59 + pixel[2] * 0.11


def ramp(image):
    """Eight shades from the colours of a picture, dark to light."""
    pixels = sorted((p for p in image.convert("RGBA").getdata() if p[3] > 200), key=luminance)
    dark, middle, light = (pixels[int((len(pixels) - 1) * at)][:3] for at in (0.04, 0.5, 0.97))
    if luminance(light) - luminance(dark) < 60:
        dark = tuple(int(c * 0.6) for c in dark)
        light = tuple(min(255, int(c * 1.2) + 12) for c in light)

    def mix(a, b, part):
        return tuple(round(p + (q - p) * part) for p, q in zip(a, b)) + (255,)

    return [mix(dark, middle, at / 4) if at < 4 else mix(middle, light, (at - 4) / 3) for at in range(8)]


def draw(text, shades):
    lines = rows(text)
    image = Image.new("RGBA", (len(lines[0]), len(lines)))
    for y, line in enumerate(lines):
        assert len(line) == len(lines[0]), (y, line)
        for x, shade in enumerate(line):
            if shade != ".":
                image.putpixel((x, y), shades if shade == "#" else shades[int(shade)])
    return image


def panel(shades, pattern=PLATE):
    image = Image.new("RGBA", (16, 16))
    image.putdata([shades[at] for at in pattern])
    return image


def first(path):
    """The first frame of a texture."""
    image = Image.open(path).convert("RGBA")
    return image.crop((0, 0, image.width, min(image.width, image.height)))


def reshape(path, text):
    draw(text, ramp(first(path))).save(path)


def replate(path, is_metal, shades):
    """Puts the panel wherever a texture shows its metal, and keeps the rest of the picture."""
    image = Image.open(path).convert("RGBA")
    old = image.copy()
    for y in range(image.height):
        for x in range(image.width):
            top = y // 16 * 16
            if not is_metal(old.getpixel((x, y))):
                continue
            around = [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]
            around = [(a, b) for a, b in around if 0 <= a < image.width and top <= b < min(top + 16, image.height)]
            edge = any(old.getpixel(at)[3] == 0 for at in around)
            image.putpixel((x, y), shades[1] if edge else shades[PLATE[(y - top) * 16 + x]])
    image.save(path)


def grey(pixel):
    return pixel[3] > 0 and max(pixel[:3]) - min(pixel[:3]) <= 6 and pixel[0] <= 92


def board(path):
    """The crafting board of the handheld table, on the original's handle."""
    image = Image.open(path).convert("RGBA")
    wood = [(58, 36, 18), (84, 53, 27), (118, 77, 41), (146, 98, 54), (170, 118, 68)]
    for y in range(10):
        for x in range(10):
            edge = x in (0, 9) or y in (0, 9)
            line = x in (3, 6) or y in (3, 6)
            shade = 0 if edge else 1 if line else 4 if (x % 3, y % 3) == (1, 1) else 3 if x % 3 == 1 or y % 3 == 1 else 2
            image.putpixel((6 + x, y), (*wood[shade], 255))
    image.save(path)
