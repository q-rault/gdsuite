"""Makes the Asset Store media from the editor screenshots that
docs/scripts/editor-screenshots.sh takes: each screenshot is 1920x1080, a
caption at the top and the part of the editor that shows it below; the 16:9
thumbnail; and the featured image of the home page carousel.

    python3 store/compose.py RAW_DIR OUT_DIR

Needs Pillow, and the Inter and DejaVu Sans Mono fonts (fonts-inter and
fonts-dejavu-core on Ubuntu; FONT_DIR points at another folder with
Inter-*.otf and DejaVuSansMono*.ttf).
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

W, H = 1920, 1080
CAPTION_H = 230
MARGIN = 56
BACKGROUND = (24, 29, 37)
GODOT_BLUE = (71, 140, 191)
TEXT = (240, 244, 248)
FAINT = (160, 172, 186)
GREEN = (120, 200, 120)
RED = (240, 110, 110)
TERMINAL = (13, 17, 23)

FONT_DIRS = [
    Path(os.environ.get("FONT_DIR", "/nonexistent")),
    Path("/usr/share/fonts/opentype/inter"),
    Path("/usr/share/fonts/truetype/dejavu"),
]

# The story of the docs' Welcome page: check, then test, in the editor or in
# CI. File name, caption, the line under it, and how it is made.
SHOTS = [
    (
        "1-check",
        "Check your whole project in one click",
        "Godot's errors and warnings, lint, formatting and code health, in one dock",
        "welcome",
    ),
    (
        "2-problems",
        "Every problem, with its line and what to do",
        "Errors in every script and scene, also in the ones you haven't opened",
        "problems",
    ),
    (
        "3-tests",
        "Run your tests in the editor",
        "See which test fails and why, next to its code",
        "tests",
    ),
    (
        "4-format",
        "Format a script in one click",
        "On save or with Shift+Alt+F, the same way every time",
        "format",
    ),
    (
        "5-health",
        "A map of your whole project",
        "Scripts, scenes and resources, their links, signals and cycles",
        "graph",
    ),
    (
        "6-code",
        "Rename symbols and add types",
        "Right in Godot's script editor: tick the files and places to change",
        "code",
    ),
    (
        "7-terminal",
        "The same check in a terminal and in CI",
        "One gdsuite.toml for the editor, the command line and GitHub Actions",
        "terminal",
    ),
    (
        "8-setup",
        "One click to set up",
        "GDSuite downloads its program and checks it against the addon's SHA-256",
        "setup",
    ),
]


def font(name: str, size: int) -> ImageFont.FreeTypeFont:
    files = {
        "Bold": ["Inter-Bold.otf"],
        "SemiBold": ["Inter-SemiBold.otf"],
        "Medium": ["Inter-Medium.otf"],
        "Regular": ["Inter-Regular.otf"],
        "Mono": ["DejaVuSansMono.ttf"],
        "MonoBold": ["DejaVuSansMono-Bold.ttf"],
    }[name]
    for folder in FONT_DIRS:
        for file in files:
            if (folder / file).exists():
                return ImageFont.truetype(str(folder / file), size)
    sys.exit(f"no font {files[0]}: install fonts-inter and fonts-dejavu-core, or set FONT_DIR")


def canvas(caption: str, line: str) -> Image.Image:
    image = Image.new("RGB", (W, H), BACKGROUND)
    draw = ImageDraw.Draw(image)
    draw.rectangle((0, 0, W, 6), fill=GODOT_BLUE)
    draw.text((W / 2, 92), caption, font=font("SemiBold", 62), fill=TEXT, anchor="mm")
    draw.text((W / 2, 162), line, font=font("Regular", 32), fill=FAINT, anchor="mm")
    return image


def raw_image(raw: Path, name: str, part: str | None = None) -> Image.Image:
    image = Image.open(raw / f"{name}.png").convert("RGB")
    if part is None:
        return image
    rect = json.loads((raw / f"{name}.json").read_text())["marks"][part]
    x, y, w, h = rect["x"], rect["y"], rect["w"], rect["h"]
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


AREA = (MARGIN, CAPTION_H, W - MARGIN, H - MARGIN)


def editor_shot(raw: Path, name: str, part: str | None) -> Image.Image:
    return raw_image(raw, name, part)


def format_shot(raw: Path, image: Image.Image) -> None:
    draw = ImageDraw.Draw(image)
    gap = 120
    half = (W - 2 * MARGIN - gap) // 2
    top = CAPTION_H + 50
    names = ["format_before", "format_after"]
    # Both scripts at the same size: the larger of their texts.
    rects = [json.loads((raw / f"{name}.json").read_text())["marks"]["code"] for name in names]
    w = max(rect["w"] for rect in rects)
    h = max(rect["h"] for rect in rects)
    for index, (name, label) in enumerate(zip(names, ["Before", "After"])):
        x, y = rects[index]["x"], rects[index]["y"]
        shot = Image.open(raw / f"{name}.png").convert("RGB")
        shot = shot.crop((int(x), int(y), int(x + w), int(y + h)))
        left = MARGIN + index * (half + gap)
        draw.text((left + half / 2, top - 22), label, font=font("Medium", 32), fill=FAINT, anchor="mm")
        paste(image, shot, (left, top, left + half, H - MARGIN))
    draw.text((W / 2, (top + H - MARGIN) / 2), "→", font=font("SemiBold", 72), fill=GODOT_BLUE, anchor="mm")


def terminal_shot(raw: Path) -> Image.Image:
    """A terminal window with `gdsuite check --fix` and what it printed."""
    lines = (raw / "check.txt").read_text().rstrip("\n").splitlines()
    mono = font("Mono", 26)
    bold = font("MonoBold", 26)
    line_h = 40
    width = 1480
    height = 64 + 40 + line_h * (len(lines) + 1) + 40
    shot = Image.new("RGB", (width, height), TERMINAL)
    draw = ImageDraw.Draw(shot)
    draw.rectangle((0, 0, width, 64), fill=(32, 38, 48))
    for index, color in enumerate([(237, 106, 94), (245, 191, 79), (98, 197, 84)]):
        cx = 36 + index * 34
        draw.ellipse((cx - 9, 23, cx + 9, 41), fill=color)
    draw.text((width / 2, 32), "my-game", font=font("Medium", 24), fill=FAINT, anchor="mm")
    y = 64 + 40
    draw.text((40, y), "$", font=bold, fill=GODOT_BLUE)
    draw.text((72, y), "gdsuite check --fix", font=bold, fill=TEXT)
    for line in lines:
        y += line_h
        color = TEXT
        if line.startswith("pass:"):
            color = GREEN
        elif line.startswith("error"):
            color = RED
        elif ": error[" in line or ": warning[" in line:
            color = FAINT
        # Long lines are cut, as a terminal of that width would wrap them.
        while draw.textlength(line, font=mono) > width - 80:
            line = line[:-2] + "…"
        draw.text((40, y), line, font=mono, fill=color)
    return shot


def code_shot(raw: Path, image: Image.Image) -> None:
    """The right-click menu of the script editor beside the Symbols dock
    as it renames, each place ticked or not."""
    draw = ImageDraw.Draw(image)
    gap = 80
    top = CAPTION_H + 50
    menu = Image.open(raw / "types.png").convert("RGB")
    rename = Image.open(raw / "rename_dock.png").convert("RGB")
    # The menu a little narrower than the window, both as high as they can.
    left_w = round((W - 2 * MARGIN - gap) * 0.32)
    boxes = [
        (MARGIN, top, MARGIN + left_w, H - MARGIN),
        (MARGIN + left_w + gap, top, W - MARGIN, H - MARGIN),
    ]
    for shot, box, label in zip([menu, rename], boxes, ["Right-click", "Rename Symbol"]):
        draw.text(((box[0] + box[2]) / 2, top - 22), label, font=font("Medium", 32), fill=FAINT, anchor="mm")
        paste(image, shot, box, most=1.6)


def setup_shot(raw: Path, image: Image.Image) -> None:
    """The window over the editor, which is dimmed behind it."""
    editor = raw_image(raw, "setup").filter(ImageFilter.GaussianBlur(3))
    editor = Image.blend(editor, Image.new("RGB", editor.size, BACKGROUND), 0.55)
    paste(image, editor, AREA)
    paste(image, raw_image(raw, "setup", "dialog"), AREA, most=1.4)


def logo(raw: Path, size: int) -> Image.Image:
    """The addon's Check icon (Lucide's file-check, which the capture plugin
    draws large with Godot as icon.png), on a Godot blue tile."""
    tile = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    ImageDraw.Draw(tile).rounded_rectangle((0, 0, size - 1, size - 1), size * 0.22, GODOT_BLUE)
    icon = Image.open(raw / "icon.png").convert("RGBA")
    inner = round(size * 0.62)
    icon = icon.resize((inner, inner), Image.LANCZOS)
    at = (size - inner) // 2
    tile.alpha_composite(icon, (at, at))
    return tile


def thumbnail(raw: Path) -> Image.Image:
    """The mark, the name and what it does, over the Problems dock close up:
    the store shows thumbnails small, and rejects those mostly text."""
    image = Image.new("RGB", (W, H), BACKGROUND)
    glow = Image.new("L", (W, H), 0)
    ImageDraw.Draw(glow).ellipse((-W * 0.2, -H * 0.6, W * 0.7, H * 0.5), 90)
    glow = glow.filter(ImageFilter.GaussianBlur(220))
    image.paste(GODOT_BLUE, (0, 0), glow)
    # The mark as tall as the text beside it: from the top of the name's
    # capitals to the line's baseline, both centred on the page.
    draw = ImageDraw.Draw(image)
    name, line = font("Bold", 200), font("SemiBold", 96)
    gap, between = 64, 112
    top = -name.getbbox("GDSuite", anchor="ls")[1]
    height = top + between
    tagline = "Check & test your Godot game"
    width = round(max(name.getlength("GDSuite"), line.getlength(tagline)))
    mark = logo(raw, height)
    left = (W - (mark.width + gap + width)) // 2
    y = 70
    image.paste(mark, (left, y), mark)
    x = left + mark.width + gap
    # Bold capitals sit a little right of where they're drawn.
    draw.text((x - 8, y + top), "GDSuite", font=name, fill=TEXT, anchor="ls")
    draw.text((x, y + top + between), tagline, font=line, fill=TEXT, anchor="ls")
    # The Problems dock as a check leaves it, close up, running off the
    # bottom edge: its buttons and first rows.
    dock = json.loads((raw / "welcome.json").read_text())["marks"]["problems"]
    x0, y0, w = int(dock["x"]), int(dock["y"]), int(dock["w"])
    shot = raw_image(raw, "welcome").crop((x0, y0, x0 + w, y0 + 360))
    below = y + height + 80
    tall = round(shot.height * (W - 2 * MARGIN) / w)
    paste(image, shot, (MARGIN, below, W - MARGIN, below + tall))
    return image


def featured(raw: Path) -> Image.Image:
    """The home page carousel's banner: the editor's middle column large, as
    it shows a check, and the mark and name beside it. Little text, and none
    near the edges, which carousels crop or cover."""
    image = Image.new("RGB", (W, H), BACKGROUND)
    glow = Image.new("L", (W, H), 0)
    ImageDraw.Draw(glow).ellipse((-W * 0.25, -H * 0.3, W * 0.55, H * 1.2), 100)
    glow = glow.filter(ImageFilter.GaussianBlur(240))
    image.paste(GODOT_BLUE, (0, 0), glow)
    # The code with its error and the Problems dock under it.
    problems = json.loads((raw / "welcome.json").read_text())["marks"]["problems"]
    left, right = problems["x"], problems["x"] + problems["w"]
    # Without the dock's empty bottom.
    bottom = int(problems["y"] + problems["h"] - 70)
    shot = raw_image(raw, "welcome").crop((int(left), 40, int(right), bottom))
    paste(image, shot, (800, 110, W - 130, H - 110))
    mark = logo(raw, 200)
    image.paste(mark, (170, 300), mark)
    draw = ImageDraw.Draw(image)
    draw.text((166, 640), "GDSuite", font=font("Bold", 124), fill=TEXT, anchor="ls")
    for row, line in enumerate(["Check code & test", "your Godot game"]):
        draw.text((170, 724 + row * 60), line, font=font("Medium", 50), fill=FAINT, anchor="ls")
    return image


def main() -> None:
    raw, out = Path(sys.argv[1]), Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    for file_name, caption, line, kind in SHOTS:
        image = canvas(caption, line)
        if kind == "format":
            format_shot(raw, image)
        elif kind == "setup":
            setup_shot(raw, image)
        elif kind == "code":
            code_shot(raw, image)
        elif kind == "terminal":
            paste(image, terminal_shot(raw), AREA, most=1.0)
        elif kind == "welcome":
            paste(image, editor_shot(raw, "welcome", None), AREA)
        else:
            # problems.png and tests.png are the middle column already.
            paste(image, editor_shot(raw, kind, "dock" if kind == "graph" else None), AREA)
        image.save(out / f"screenshot-{file_name}.png", optimize=True)
    thumbnail(raw).save(out / "thumbnail.png", optimize=True)
    featured(raw).save(out / "featured.png", optimize=True)
    print(f"saved the Asset Store media in {out}")


if __name__ == "__main__":
    main()
