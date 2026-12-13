"""Render TUI screenshot cell dumps (target/screenshots/*.json, produced by
`cargo test --release screenshot_export -- --ignored`) into PNG images in
assets/screenshots/, using a monospace system font.

Requires Pillow:  pip install pillow
Usage:            python scripts/render_screenshots.py
"""
import glob
import os
import sys

try:
    from PIL import Image, ImageDraw, ImageFont
except ImportError:
    sys.exit("Pillow is required: pip install pillow")

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC_DIR = os.path.join(ROOT, "target", "screenshots")
OUT_DIR = os.path.join(ROOT, "assets", "screenshots")

FONT_CANDIDATES = {
    (False, False): [
        r"C:\Windows\Fonts\consola.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ],
    (True, False): [
        r"C:\Windows\Fonts\consolab.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
    ],
    (False, True): [
        r"C:\Windows\Fonts\consolai.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Oblique.ttf",
    ],
    (True, True): [
        r"C:\Windows\Fonts\consolaz.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-BoldOblique.ttf",
    ],
}
FONT_SIZE = 16


def load_font(bold, italic):
    for path in FONT_CANDIDATES.get((bold, italic), []) + FONT_CANDIDATES[(False, False)]:
        if os.path.exists(path):
            return ImageFont.truetype(path, FONT_SIZE)
    return ImageFont.load_default()


def hex_to_rgb(value, fallback):
    if not value or value == "default":
        return fallback
    value = value.lstrip("#")
    return tuple(int(value[i:i + 2], 16) for i in (0, 2, 4))


def main():
    import json

    os.makedirs(OUT_DIR, exist_ok=True)
    files = sorted(glob.glob(os.path.join(SRC_DIR, "*.json")))
    if not files:
        sys.exit(f"no cell dumps in {SRC_DIR} — run the screenshot_export test first")

    fonts = {(b, i): load_font(b, i) for b in (False, True) for i in (False, True)}
    probe = fonts[(False, False)]
    cell_w = max(1, round(probe.getlength("MMMMMMMMMM") / 10))
    cell_h = int(FONT_SIZE * 1.35)

    for path in files:
        with open(path, encoding="utf-8") as fh:
            data = json.load(fh)
        cols, rows = data["cols"], data["rows"]
        panel = hex_to_rgb(data.get("panel"), (25, 25, 40))
        default_fg = (230, 230, 240)
        img = Image.new("RGB", (cols * cell_w, rows * cell_h), panel)
        draw = ImageDraw.Draw(img)
        for index, cell in enumerate(data["cells"]):
            x = (index % cols) * cell_w
            y = (index // cols) * cell_h
            bg = hex_to_rgb(cell.get("bg"), panel)
            if bg != panel:
                draw.rectangle([x, y, x + cell_w - 1, y + cell_h - 1], fill=bg)
            ch = cell.get("ch") or " "
            if ch == " ":
                continue
            fg = hex_to_rgb(cell.get("fg"), default_fg)
            font = fonts[(bool(cell.get("bold")), bool(cell.get("italic")))]
            draw.text((x + 1, y + 2), ch, font=font, fill=fg)
        out = os.path.join(OUT_DIR, data["name"] + ".png")
        img.save(out, optimize=True)
        print(f"{out}  ({img.size[0]}x{img.size[1]})")


if __name__ == "__main__":
    main()
