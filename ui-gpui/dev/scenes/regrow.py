# Big trees drawn tree by tree in absolute coordinates (a cast shadow, a trunk rect, the body, its lit half, snow
# caps), all one pine and all lit and shadowed as if the sun stood left of every one of them. Each is regrown here
# as a tree of its own kind (trees.py) at the same foot and height, lit on the side the sun is on, its shadow laid
# away from the sun, its foot set into the snow.
#
#   python dev/scenes/regrow.py snow SCENE.svg
import math
import random
import re
import sys

from cast import tree_shadow, fading, _fades, _mix
from standing import CROWN, HEIGHT
from trees import tree

SCENES = {
    # shadow: the old shadow's fill; kinds in the order the trees are met (left to right as written).
    "snow": dict(sun=(384, 220), shadow="#9fb3d6", snow="#f4f7fc", ground="#eef2f9", length=0.45, shade="#7f95c2",
                 alpha=0.55, kinds=["spruce", "bare", "fir", "spruce", "bare", "fir", "spruce", "fir", "fir", "spruce"]),
    # Dalat: no old shadow; each tree starts at its trunk rect (one of these fills), all lit from the left.
    # (Broadleaves: a shore of pines read as a pine forest. The last tree, at the right hill's very edge, stood off it
    # over the water and is taken away: None.)
    "dalat": dict(sun=(480, 260), trunks=("#163832", "#1f4a40"), snow=None, ground="#173a34", length=0.35,
                  shade="#08201c", alpha=0.4, kinds=["oak", "canopy", "umbrella", "oval", "birch", "oak", "poplar", None],
                  lower={"oak": 0.58, "canopy": 0.55, "umbrella": 0.6, "oval": 0.72}),
}

ELEMENT = re.compile(r'<(path|rect)\b[^>]*?fill="(#[0-9a-f]{6})"[^>]*/>')


def run(name, path):
    cfg = SCENES[name]
    s = open(path, encoding="utf-8").read()
    rng = random.Random(name)
    sx, sy = cfg["sun"]
    edits = []
    RECT = re.compile(r'<rect x="([-\d.]+)" y="([-\d.]+)" width="([\d.]+)" height="([\d.]+)" fill="(#[0-9a-f]{6})"[^>]*/>')
    if "trunks" in cfg:
        starts = [m for m in RECT.finditer(s) if m.group(5) in cfg["trunks"]
                  and re.match(r'<path d="M[-\d.]+,[-\d.]+ L', s[m.end():])]
    else:
        starts = [m for m in re.finditer(r'<path d="[^"]+" fill="' + cfg["shadow"] + r'" fill-opacity="[\d.]+"/>', s)]
    for i, sh in enumerate(starts):
        rect = sh if "trunks" in cfg else RECT.match(s, sh.end())
        if not rect:
            continue
        x0, y0, w, h = (float(rect.group(k)) for k in (1, 2, 3, 4))
        dark = rect.group(5)
        # The tree's own elements: its body (the rect's colour), its lit half, its snow caps.
        end = rect.end()
        lit = None
        top = y0
        for n, el in enumerate(ELEMENT.finditer(s, end)):
            if el.start() != end or ("trunks" in cfg and n == 2):
                break                              # a trunk-led tree is its rect, its body and its lit half
            f = el.group(2)
            if f not in (dark, cfg["snow"]) and lit is not None:
                break
            if f not in (dark, cfg["snow"]):
                lit = f
            d = re.search(r' d="M([-\d.]+),([-\d.]+)', el.group(0))
            if d and f == dark:
                top = min(top, float(d.group(2)))
            end = el.end()
        x = x0 + w / 2
        base = y0 + h - 4
        H = base - top
        kind = cfg["kinds"][i % len(cfg["kinds"])]
        if kind is None:
            edits.append((sh.start(), end, ""))
            continue
        if kind in ("bare", "birch"):
            H *= 0.8                               # a broadleaf in winter stands lower than the spruces
        H *= cfg.get("lower", {}).get(kind, 1.0)   # a broad crown at a pine's height dwarfed the shore
        size = H / (300 * HEIGHT[kind])
        side = 1 if sx > x else -1
        body = "".join(tree(kind, rng, x, base, size, side, dark, lit or dark, 0.5, 0, cfg["snow"]))
        crown = CROWN[kind] * H
        shadow = fading(tree_shadow(cfg["sun"], x, base, H, crown, cfg["length"], max(2, w * 0.4)),
                        (x, base), (x + (x - sx) / math.hypot(x - sx, base - sy) * H * cfg["length"],
                                    base + (base - sy) / math.hypot(x - sx, base - sy) * H * cfg["length"]),
                        cfg["shade"], cfg["alpha"])
        mw = max(6.0, w * 1.6)
        mound = (f'<path d="M{x - mw:.1f},{base + 3:.1f} Q{x - mw * 0.5:.1f},{base - mw * 0.35:.1f} {x:.1f},{base - mw * 0.3:.1f} '
                 f'Q{x + mw * 0.55:.1f},{base - mw * 0.32:.1f} {x + mw:.1f},{base + 3:.1f} Z" fill="{cfg["ground"]}"/>')
        edits.append((sh.start(), end, shadow + body + mound))
    for a, b, text in sorted(edits, reverse=True):
        s = s[:a] + text + s[b:]
    at = s.find(">", s.find("<svg")) + 1
    s = s[:at] + "<defs>" + "".join(_fades) + "</defs>" + s[at:]
    open(path, "w", encoding="utf-8", newline="").write(s)
    print(name, "trees regrown:", len(edits))


if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2])
