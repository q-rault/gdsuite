"""Makes the Asset Store media from capture.gd's raw screenshots: each
screenshot is 1920x1080, a short caption at the top and the part of the
editor that shows it below; and the 16:9 thumbnail.

    python3 compose.py RAW_DIR OUT_DIR
"""

import json
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

W, H = 1920, 1080
CAPTION_H = 170
MARGIN = 56
BACKGROUND = (24, 29, 37)
GODOT_BLUE = (71, 140, 191)
TEXT = (240, 244, 248)
FAINT = (160, 172, 186)
FONTS = Path("/usr/share/fonts/opentype/inter")

# name, caption, raw image, part to crop
SHOTS = [
    ("1-overview", "Format, lint and test your scripts, right in Godot", "overview", None),
    ("2-problems", "Every problem in one place, with its line", "problems", "center"),
    ("3-format", "One click formats a script", None, None),
    ("4-tests", "See which test fails, and why", "tests", "center"),
    ("5-health", "See which scripts depend on which", "graph", "bottom"),
    ("6-setup", "One click to set up", "setup", "dialog"),
]


def font(weight: str, size: int) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(str(FONTS / f"Inter-{weight}.otf"), size)


def canvas(caption: str) -> Image.Image:
    image = Image.new("RGB", (W, H), BACKGROUND)
    draw = ImageDraw.Draw(image)
    draw.rectangle((0, 0, W, 6), fill=GODOT_BLUE)
    title = font("SemiBold", 60)
    width = draw.textlength(caption, font=title)
    draw.text(((W - width) / 2, CAPTION_H / 2 + 6), caption, font=title, fill=TEXT, anchor="lm")
    return image


def crop(raw: Path, name: str, part: str | None) -> Image.Image:
    image = Image.open(raw / f"{name}.png").convert("RGB")
    if part is None:
        return image
    x, y, w, h = json.loads((raw / f"{name}.json").read_text())[part]
    return image.crop((int(x), int(y), int(x + w), int(y + h)))


def paste(
    image: Image.Image, shot: Image.Image, box: tuple[int, int, int, int], most: float = 9.0
) -> None:
    """Fits `shot` in `box`, centred, with rounded corners and a shadow."""
    left, top, right, bottom = box
    scale = min((right - left) / shot.width, (bottom - top) / shot.height, most)
    size = (round(shot.width * scale), round(shot.height * scale))
    shot = shot.resize(size, Image.LANCZOS)
    x = left + (right - left - size[0]) // 2
    y = top + (bottom - top - size[1]) // 2
    shadow = Image.new("L", image.size, 0)
    ImageDraw.Draw(shadow).rounded_rectangle((x, y + 10, x + size[0], y + size[1] + 10), 14, 140)
    shadow = shadow.filter(ImageFilter.GaussianBlur(18))
    image.paste((0, 0, 0), (0, 0), shadow)
    mask = Image.new("L", size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, size[0] - 1, size[1] - 1), 12, 255)
    image.paste(shot, (x, y), mask)


def screenshot(raw: Path, caption: str, name: str, part: str | None) -> Image.Image:
    image = canvas(caption)
    paste(image, crop(raw, name, part), (MARGIN, CAPTION_H, W - MARGIN, H - MARGIN))
    return image


def format_shot(raw: Path, caption: str) -> Image.Image:
    image = canvas(caption)
    draw = ImageDraw.Draw(image)
    label = font("Medium", 34)
    gap = 120
    half = (W - 2 * MARGIN - gap) // 2
    top = CAPTION_H + 60
    names = ["format_before", "format_after"]
    # Both scripts at the same size: the larger of their texts.
    rects = [json.loads((raw / f"{name}.json").read_text())["code_text"] for name in names]
    w = max(rect[2] for rect in rects)
    h = max(rect[3] for rect in rects)
    for index, (name, text) in enumerate(zip(names, ["Before", "After"])):
        x, y = rects[index][:2]
        shot = Image.open(raw / f"{name}.png").convert("RGB").crop((int(x), int(y), int(x + w), int(y + h)))
        left = MARGIN + index * (half + gap)
        draw.text((left + half / 2, top - 30), text, font=label, fill=FAINT, anchor="mm")
        paste(image, shot, (left, top, left + half, H - MARGIN))
    arrow = font("SemiBold", 72)
    draw.text((W / 2, (top + H - MARGIN) / 2), "→", font=arrow, fill=GODOT_BLUE, anchor="mm")
    return image


def dialog_shot(raw: Path, caption: str) -> Image.Image:
    """The window over the editor, which is dimmed behind it."""
    image = canvas(caption)
    box = (MARGIN, CAPTION_H, W - MARGIN, H - MARGIN)
    editor = crop(raw, "setup", None).filter(ImageFilter.GaussianBlur(3))
    editor = Image.blend(editor, Image.new("RGB", editor.size, BACKGROUND), 0.55)
    paste(image, editor, box)
    paste(image, crop(raw, "setup", "dialog"), box, most=1.0)
    return image


def logo(size: int) -> Image.Image:
    """The Check icon of the addon, on a Godot blue tile."""
    scale = size / 16
    tile = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(tile)
    draw.rounded_rectangle((0, 0, size - 1, size - 1), size * 0.22, GODOT_BLUE)
    inner = 0.62
    offset = size * (1 - inner) / 2

    def point(x: float, y: float) -> tuple[float, float]:
        return (offset + x * scale * inner, offset + y * scale * inner)

    width = round(1.5 * scale * inner)
    page = [point(7.5, 14.5), point(3, 14.5), point(3, 1.5), point(9.5, 1.5), point(13, 5), point(13, 8)]
    draw.line(page, fill="white", width=width, joint="curve")
    for x, y in page[1:-1]:
        cx, cy = point(x, y)
        draw.ellipse((cx - width / 2, cy - width / 2, cx + width / 2, cy + width / 2), "white")
    check = [point(8.5, 11.5), point(10.7, 13.7), point(14.7, 9.3)]
    draw.line(check, fill="white", width=round(1.8 * scale * inner), joint="curve")
    return tile


def thumbnail() -> Image.Image:
    """Drawn at twice the size, then halved: smooth edges."""
    return _thumbnail().resize((1920, 1080), Image.LANCZOS)


def _thumbnail() -> Image.Image:
    w, h = 3840, 2160
    image = Image.new("RGB", (w, h), BACKGROUND)
    glow = Image.new("L", (w, h), 0)
    ImageDraw.Draw(glow).ellipse((w * 0.05, h * 0.0, w * 0.6, h * 1.0), 90)
    glow = glow.filter(ImageFilter.GaussianBlur(440))
    image.paste(GODOT_BLUE, (0, 0), glow)
    mark = logo(840)
    image.paste(mark, (460, (h - 840) // 2), mark)
    draw = ImageDraw.Draw(image)
    draw.text((1560, h / 2 - 80), "GDSuite", font=font("Bold", 440), fill=TEXT, anchor="ls")
    draw.text((1580, h / 2 + 220), "Format · Lint · Test", font=font("Medium", 192), fill=FAINT, anchor="ls")
    return image


def main() -> None:
    raw, out = Path(sys.argv[1]), Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    for file_name, caption, name, part in SHOTS:
        if name is None:
            image = format_shot(raw, caption)
        elif part == "dialog":
            image = dialog_shot(raw, caption)
        else:
            image = screenshot(raw, caption, name, part)
        image.save(out / f"screenshot-{file_name}.png", optimize=True)
    thumbnail().save(out / "thumbnail.png", optimize=True)
    print(f"saved the screenshots and thumbnail in {out}")


if __name__ == "__main__":
    main()
