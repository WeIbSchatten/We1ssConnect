"""Draws the tray icons and the background of the .dmg window. The results are committed; run this
again after changing the mark: python scripts/draw-images.py (needs Pillow and npm ci)."""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
TRAY = ROOT / 'rust/desktop/icons'
FONT = ROOT / 'node_modules/@expo-google-fonts/onest'
W = [(8.6, 10), (12.3, 22), (16, 13.4), (19.7, 22), (23.4, 10)]  # src/components/BrandMark.tsx, a 32 box
SMOOTH = 8


def line(draw, points, width, fill):
    draw.line(points, fill=fill, width=round(width))
    for x, y in points:
        draw.ellipse((x - width / 2, y - width / 2, x + width / 2, y + width / 2), fill=fill)


def mark(size, zoom, stroke, shadow):
    """The W alone, as an alpha mask; `zoom` enlarges it around the middle of the box."""
    big = size * SMOOTH
    mask = Image.new('L', (big, big))
    draw = ImageDraw.Draw(mask)
    at = lambda move: [(((x + move - 16) * zoom + 16) * big / 32, ((y + move - 16) * zoom + 16) * big / 32) for x, y in W]
    if shadow:
        line(draw, at(1.7), stroke * zoom * big / 32, 89)
    line(draw, at(0), stroke * zoom * big / 32, 255)
    return mask.resize((size, size), Image.LANCZOS)


def alert(image, fill, size=64):
    """A dot in the corner with a clear ring around it."""
    big = Image.new('L', (size * SMOOTH,) * 2)
    ring = big.copy()
    box = lambda r: tuple(v * SMOOTH for v in (size - 13 - r, size - 13 - r, size - 13 + r, size - 13 + r))
    ImageDraw.Draw(big).ellipse(box(11), fill=255)
    ImageDraw.Draw(ring).ellipse(box(15), fill=255)
    image.paste((0, 0, 0, 0), mask=ring.resize((size, size), Image.LANCZOS))
    image.paste(fill, mask=big.resize((size, size), Image.LANCZOS))
    return image


def faded(image, share):
    image.putalpha(image.getchannel('A').point(lambda a: round(a * share)))
    return image


def tray():
    tile = Image.open(TRAY / 'tray.png').convert('RGBA')
    faded(tile.copy(), 0.45).save(TRAY / 'tray-off.png')
    alert(tile.copy(), (236, 72, 72, 255)).save(TRAY / 'tray-alert.png')
    # macOS colours these itself: only the alpha counts.
    template = Image.new('RGBA', (64, 64))
    template.putalpha(mark(64, 1.72, 3.2, shadow=False))
    template.save(TRAY / 'tray-mac.png')
    faded(template.copy(), 0.45).save(TRAY / 'tray-mac-off.png')
    alert(template.copy(), (0, 0, 0, 255)).save(TRAY / 'tray-mac-alert.png')


def dmg():
    """640x400 points, icons centred at 170 and 470 across, 180 down (scripts/dmg-settings.py)."""
    out = ROOT / 'scripts/dmg'
    out.mkdir(exist_ok=True)
    for scale, name in ((1, 'background.png'), (2, 'background@2x.png')):
        k = scale * 4
        image = Image.new('RGB', (640 * k, 400 * k), '#f2f5fb')
        draw = ImageDraw.Draw(image)
        arrow = [(268 * k, 180 * k), (372 * k, 180 * k)]
        line(draw, arrow, 6 * k, '#1f5fd6')
        line(draw, [(350 * k, 158 * k), (372 * k, 180 * k), (350 * k, 202 * k)], 6 * k, '#1f5fd6')
        text = lambda y, weight, size, fill, words: draw.text(
            (320 * k, y * k), words, font=ImageFont.truetype(next(FONT.rglob(f'Onest_{weight}.ttf')), size * k), fill=fill, anchor='mm')
        text(52, '600SemiBold', 19, '#0e1a33', 'Перетащите We1ssConnect в «Программы»')
        text(78, '500Medium', 13, '#3f4d68', 'Drag We1ssConnect to Applications')
        text(318, '500Medium', 13, '#3f4d68', 'Затем закройте это окно и извлеките диск')
        text(340, '500Medium', 12, '#5b6884', 'Then close this window and eject the disk')
        image.resize((640 * scale, 400 * scale), Image.LANCZOS).save(out / name, optimize=True)


tray()
dmg()
