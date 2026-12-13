"""Build a patched monospace font with custom AI-provider logo glyphs.

Merges SVG logos from assets/icons/*.svg into a base monospace font
(JetBrains Mono, Cascadia Code or Consolas) at dedicated Private Use Area
codepoints, so Contexa can render real vector brand icons in the terminal
when `provider_icons` is set to "custom_font" in settings.json:

    anthropic.svg   -> U+E001
    deepseek.svg    -> U+E002
    xai.svg         -> U+E003
    zai.svg         -> U+E004
    opencode.svg    -> U+E005
    openrouter.svg  -> U+E006
    (any other .svg -> next free codepoints from U+E007)

Supported SVG elements: <polygon>, <path> (M/L/H/V/C/Z, cubic segments are
flattened), <rect>, <circle>.

Requirements:  pip install fonttools

Usage:
    python scripts/build_custom_font.py [--font PATH] [--icons DIR] [--out PATH]

Then install the resulting font (e.g. copy to C:\\Windows\\Fonts) and point
your Windows Terminal profile at it, e.g.:

    "font": { "face": "Consolas Contexa Icons" }
    (or merge the family name printed by this script into your profile)
"""
import argparse
import os
import sys
import xml.etree.ElementTree as ET

try:
    from fontTools.ttLib import TTFont
    from fontTools.pens.ttGlyphPen import TTGlyphPen
except ImportError:
    sys.exit("fontTools is required: pip install fonttools")

FIXED_CODEPOINTS = {
    "anthropic": 0xE001,
    "deepseek": 0xE002,
    "xai": 0xE003,
    "zai": 0xE004,
    "opencode": 0xE005,
    "openrouter": 0xE006,
}

DEFAULT_FONT_CANDIDATES = [
    r"C:\Windows\Fonts\JetBrainsMono-Regular.ttf",
    r"C:\Windows\Fonts\CascadiaCode.ttf",
    r"C:\Windows\Fonts\consola.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
]


def localname(tag):
    return tag.rsplit("}", 1)[-1]


def parse_points(text):
    values = [float(v) for v in text.replace(",", " ").split()]
    return [(values[i], values[i + 1]) for i in range(0, len(values) - 1, 2)]


def cubic_points(p0, p1, p2, p3, steps=12):
    pts = []
    for i in range(1, steps + 1):
        t = i / steps
        mt = 1 - t
        x = mt**3 * p0[0] + 3 * mt**2 * t * p1[0] + 3 * mt * t**2 * p2[0] + t**3 * p3[0]
        y = mt**3 * p0[1] + 3 * mt**2 * t * p1[1] + 3 * mt * t**2 * p2[1] + t**3 * p3[1]
        pts.append((x, y))
    return pts


def parse_path_data(d):
    """Minimal SVG path parser: M/L/H/V/C/Z -> list of contours."""
    tokens = []
    i = 0
    while i < len(d):
        ch = d[i]
        if ch in "MLHVCZmlhvcz":
            tokens.append(ch)
            i += 1
        elif ch in " \t\r\n,":
            i += 1
        else:
            j = i
            if d[j] in "+-":
                j += 1
            while j < len(d) and (d[j].isdigit() or d[j] in ".eE"):
                if d[j] in "eE" and j + 1 < len(d) and d[j + 1] in "+-":
                    j += 1
                j += 1
            tokens.append(float(d[i:j]))
            i = j

    contours = []
    current = None
    start = None
    pos = (0.0, 0.0)
    cmd = None
    idx = 0

    def finish():
        nonlocal current
        if current:
            contours.append(current)
            current = None

    def ensure():
        nonlocal current
        if current is None:
            current = [pos]

    while idx < len(tokens):
        tok = tokens[idx]
        if isinstance(tok, str):
            cmd = tok
            idx += 1
            if cmd in ("Z", "z"):
                finish()
                pos = start if start else pos
                continue
        if cmd in ("M", "m"):
            x, y = tokens[idx], tokens[idx + 1]
            idx += 2
            if cmd == "m":
                x += pos[0]
                y += pos[1]
            finish()
            pos = (x, y)
            start = pos
            current = [pos]
            cmd = "L" if cmd == "M" else "l"
        elif cmd in ("L", "l"):
            x, y = tokens[idx], tokens[idx + 1]
            idx += 2
            if cmd == "l":
                x += pos[0]
                y += pos[1]
            ensure()
            pos = (x, y)
            current.append(pos)
        elif cmd in ("H", "h"):
            x = tokens[idx]
            idx += 1
            if cmd == "h":
                x += pos[0]
            ensure()
            pos = (x, pos[1])
            current.append(pos)
        elif cmd in ("V", "v"):
            y = tokens[idx]
            idx += 1
            if cmd == "v":
                y += pos[1]
            ensure()
            pos = (pos[0], y)
            current.append(pos)
        elif cmd in ("C", "c"):
            coords = tokens[idx:idx + 6]
            idx += 6
            pts = [(coords[k], coords[k + 1]) for k in (0, 2, 4)]
            if cmd == "c":
                pts = [(x + pos[0], y + pos[1]) for x, y in pts]
            ensure()
            for pt in cubic_points(pos, pts[0], pts[1], pts[2]):
                current.append(pt)
            pos = pts[2]
        else:
            raise ValueError(f"unsupported SVG command {cmd!r} in path data")
    finish()
    return contours


def svg_contours(path):
    tree = ET.parse(path)
    root = tree.getroot()
    view_box = root.get("viewBox", "0 0 100 100")
    min_x, min_y, width, height = (float(v) for v in view_box.split())
    contours = []
    for elem in root.iter():
        kind = localname(elem.tag)
        if kind == "polygon":
            contours.append(parse_points(elem.get("points", "")))
        elif kind == "path":
            contours.extend(parse_path_data(elem.get("d", "")))
        elif kind == "rect":
            x = float(elem.get("x", 0))
            y = float(elem.get("y", 0))
            w = float(elem.get("width", 0))
            h = float(elem.get("height", 0))
            contours.append([(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
        elif kind == "circle":
            import math

            cx = float(elem.get("cx", 0))
            cy = float(elem.get("cy", 0))
            r = float(elem.get("r", 0))
            contours.append([
                (cx + r * math.cos(2 * math.pi * k / 24), cy + r * math.sin(2 * math.pi * k / 24))
                for k in range(24)
            ])
    return contours, (min_x, min_y, width, height)


def build_glyph(contours, view_box, units_per_em):
    min_x, min_y, width, height = view_box
    sx = units_per_em / width
    sy = units_per_em / height

    def map_pt(x, y):
        return (round((x - min_x) * sx), round((min_y + height - y) * sy))

    pen = TTGlyphPen(None)
    for contour in contours:
        if len(contour) < 3:
            continue
        mapped = [map_pt(x, y) for x, y in contour]
        pen.moveTo(mapped[0])
        for pt in mapped[1:]:
            pen.lineTo(pt)
        pen.closePath()
    return pen.glyph()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--font", help="base monospace TTF/OTF (auto-detected by default)")
    parser.add_argument("--icons", default=os.path.join("assets", "icons"), help="directory with .svg logos")
    parser.add_argument("--out", default=os.path.join("dist", "ContexaIcons.ttf"), help="output font path")
    args = parser.parse_args()

    base_path = args.font or next((p for p in DEFAULT_FONT_CANDIDATES if os.path.exists(p)), None)
    if not base_path or not os.path.exists(base_path):
        sys.exit("no base font found — pass --font PATH (e.g. JetBrains Mono / Cascadia Code / Consolas)")

    svg_files = sorted(
        f for f in os.listdir(args.icons) if f.lower().endswith(".svg")
    )
    if not svg_files:
        sys.exit(f"no .svg files in {args.icons}")

    assignments = {}
    used = set(FIXED_CODEPOINTS.values())
    next_free = 0xE007
    for filename in svg_files:
        stem = os.path.splitext(filename)[0].lower()
        if stem in FIXED_CODEPOINTS:
            assignments[filename] = FIXED_CODEPOINTS[stem]
        else:
            while next_free in used:
                next_free += 1
            assignments[filename] = next_free
            used.add(next_free)
            next_free += 1

    font = TTFont(base_path)
    units_per_em = font["head"].unitsPerEm
    glyph_order = font.getGlyphOrder()
    glyf = font["glyf"]
    hmtx = font["hmtx"]
    advance = hmtx["M"][0] if "M" in hmtx.metrics else units_per_em // 2

    for filename in svg_files:
        stem = os.path.splitext(filename)[0].lower()
        codepoint = assignments[filename]
        # Standard uniXXXX names survive fonts whose post table stores no
        # glyph names (e.g. Consolas, post format 3).
        glyph_name = f"uni{codepoint:04X}"
        contours, view_box = svg_contours(os.path.join(args.icons, filename))
        glyph = build_glyph(contours, view_box, units_per_em)
        if glyph_name not in glyph_order:
            glyph_order.append(glyph_name)
        glyf[glyph_name] = glyph
        hmtx[glyph_name] = (advance, 0)
        for table in font["cmap"].tables:
            if table.isUnicode():
                table.cmap[codepoint] = glyph_name
        print(f"  {filename:24} -> U+{codepoint:04X} ({glyph_name})")

    # Brand the patched font so it can be told apart in terminal settings.
    try:
        for name_id in (1, 4, 16):
            current = font["name"].getDebugName(name_id)
            if current and "Contexa" not in current:
                font["name"].setName(current + " Contexa Icons", name_id, 3, 1, 0x409)
        ps_name = font["name"].getDebugName(6) or "PatchedMono"
        if "Contexa" not in ps_name:
            font["name"].setName(ps_name + "-ContexaIcons", 6, 3, 1, 0x409)
    except Exception:
        pass

    os.makedirs(os.path.dirname(os.path.abspath(args.out)), exist_ok=True)
    font.save(args.out)
    print(f"\nWrote {args.out} from {base_path}")
    print("\nInstall it (copy into C:\\Windows\\Fonts, or right-click -> Install),")
    print("then point your terminal profile at the patched family, e.g. in")
    print("Windows Terminal settings.json:")
    print('  "font": { "face": "<Original Family> Contexa Icons" }')
    print("and set \"provider_icons\": \"custom_font\" in Contexa's settings.json.")


if __name__ == "__main__":
    main()
