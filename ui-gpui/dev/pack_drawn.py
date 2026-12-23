"""Packs the drawn rings and the drawn things that dance to a song: each drawing's pieces (its top-level groups) cut out of its page, laid in one sheet a ring
(assets/drawn/<id>.webp) and listed in src/pages/deco/drawn/parts.rs.  pack_drawn.py <drawings folder> [id ...]"""
import math, os, subprocess, sys, tempfile
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor
import numpy as np
from PIL import Image

APP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INKSCAPE = r"C:\Program Files\Inkscape\bin\inkscape.com"
SRC = sys.argv[1]
ORDER = ["dragon", "sloth", "duck", "koi", "train", "pirate", "wizard", "royal", "mushroom", "gears", "speaker", "vinyl", "crowd", "boombox", "notes"]
APART = ["koi-a-fins", "koi-b-fins"]
NAMES = {"": "http://www.w3.org/2000/svg", "xlink": "http://www.w3.org/1999/xlink", "inkscape": "http://www.inkscape.org/namespaces/inkscape", "sodipodi": "http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"}
PAGE, OUT = 1200, 800  # the page's side in units, and in sheet pixels
K = PAGE / OUT


def pieces(ring, tmp):
    # (Every pose shown and solid, whatever the drawing was saved with.)
    for ns, uri in NAMES.items():
        ET.register_namespace(ns, uri)
    page = ET.parse(f"{SRC}/{ring}.svg")
    ids = []
    for e in page.getroot():
        if e.tag.endswith("}g") and e.get("id") != "face":
            e.attrib.pop("opacity", None)
            e.attrib.pop("display", None)
            e.set("style", ";".join(v for v in (e.get("style") or "").split(";") if v.split(":")[0].strip() not in ("opacity", "display")))
            # (A group of parts that each move by themselves.)
            ids += [g.get("id") for g in e if g.tag.endswith("}g")] if e.get("id") in APART else [e.get("id")]
    svg = f"{tmp}/{ring}.svg"
    page.write(svg, encoding="utf-8")
    acts = "".join(f"export-id:{i};export-id-only;export-area-page;export-width:{OUT};export-filename:{tmp}/{ring}-{i}.png;export-do;" for i in ids)
    subprocess.run([INKSCAPE, svg, "--actions=" + acts], check=True, capture_output=True)
    out = []
    for i in ids:
        im = Image.open(f"{tmp}/{ring}-{i}.png").convert("RGBA")
        ys, xs = np.where(np.array(im)[..., 3] > 5)
        if not len(xs):
            print(ring, i, "is empty")
            continue
        x0, y0, x1, y1 = xs.min(), ys.min(), xs.max() + 1, ys.max() + 1
        mx, my = (x0 + x1) / 2, (y0 + y1) / 2
        side = 2 * (np.hypot(xs + 0.5 - mx, ys + 0.5 - my).max() + 1.5)
        side = max(side, x1 - x0, y1 - y0)
        out.append((i, mx * K, my * K, side * K, im.crop((x0, y0, x1, y1))))
    return out


def sheet(parts):
    # Shelves, the tallest first, in the width that makes the smallest sheet.
    best = None
    for width in range(max(p[4].width for p in parts) + 4, 1700, 40):
        x = y = tall = 0
        at = {}
        for p in sorted(parts, key=lambda p: -p[4].height):
            w, h = p[4].width + 2, p[4].height + 2
            if x + w > width:
                x, y, tall = 0, y + tall, 0
            at[p[0]] = (x, y)
            x, tall = x + w, max(tall, h)
        if best is None or width * (y + tall) < best[0]:
            best = (width * (y + tall), width, y + tall, at)
    _, w, h, at = best
    im = Image.new("RGBA", (w, h))
    for p in parts:
        im.paste(p[4], at[p[0]])
    return im, at


os.makedirs(f"{APP}/assets/drawn", exist_ok=True)
rings = [r for r in ORDER if os.path.exists(f"{SRC}/{r}.svg") and (len(sys.argv) < 3 or r in sys.argv[2:])]
with tempfile.TemporaryDirectory() as tmp, ThreadPoolExecutor(4) as pool:
    done = dict(zip(rings, pool.map(lambda r: pieces(r, tmp), rings)))
rs = "// Made by dev/pack_drawn.py from the drawings: a piece's name, its middle and the side it turns in on the page, and its\n// place in the sheet.\nuse super::Part;\n\npub(super) const RINGS: &[(&str, &[u8], &[Part])] = &[\n"
for ring, parts in done.items():
    im, at = sheet(parts)
    file = f"{APP}/assets/drawn/{ring}.webp"
    im.save(file, quality=90, alpha_quality=95, method=6)
    print(ring, len(parts), "pieces", im.size, os.path.getsize(file) // 1024, "KB")
    rs += f'    ("{ring}", include_bytes!("../../../../assets/drawn/{ring}.webp"), &[\n'
    for n, x, y, side, p in parts:
        sx, sy = at[n]
        rs += f'        Part {{ name: "{n}", x: {x:.1f}, y: {y:.1f}, side: {side:.1f}, sheet: [{sx}, {sy}, {p.width}, {p.height}] }},\n'
    rs += "    ]),\n"
os.makedirs(f"{APP}/src/pages/deco/drawn", exist_ok=True)
open(f"{APP}/src/pages/deco/drawn/parts.rs", "w", encoding="utf-8", newline="\n").write(rs + "];\n")
