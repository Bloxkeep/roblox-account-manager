# Reflections that show: a picture whose mirrored shapes (each shore thing flipped about its waterline) were drawn
# under its water, so the water's near-opaque bands hid them. They are moved over the water, as strong as calm water
# gives back a dark shape (the nearer the stronger), fading away from the shore, crossed by thin ripples.
#
#   python dev/scenes/reflect.py halong SCENE.svg
import random
import re
import sys

SCENES = {
    # mirrored: the waterlines the reflections hang from, with the strength each row's reflection gets; water: the
    # id of the last water band (they go after it); fade: where they have faded to a third.
    "halong": dict(mirrored={600: 0.22, 606: 0.32, 612: 0.42, 618: 0.55}, water="l10", fade=900, ripple="#f2dcb4",
                   ripples=(600, 820), seed=4),
}


def run(name, path):
    cfg = SCENES[name]
    s = open(path, encoding="utf-8").read()
    if 'id="reflections"' in s:
        sys.exit(f"{path}: already done")
    moved = []
    defs = []
    for m in list(re.finditer(r'<path d="M(-?[\d.]+),(\d+) L-?[\d.]+,([\d.]+)[^"]*" fill="(#[0-9a-f]{6})" fill-opacity="([\d.]+)"\s*/>', s))[::-1]:
        y0, y1 = int(m.group(2)), float(m.group(3))
        if y0 not in cfg["mirrored"] or y1 <= y0:          # flipped: from the waterline downwards
            continue
        a = cfg["mirrored"][y0]
        gid = f"rf{len(defs)}"
        defs.append(f'<linearGradient id="{gid}" gradientUnits="userSpaceOnUse" x1="0" y1="{y0}" x2="0" y2="{cfg["fade"]}">'
                    f'<stop offset="0" stop-color="{m.group(4)}" stop-opacity="{a}"/>'
                    f'<stop offset="1" stop-color="{m.group(4)}" stop-opacity="{a / 3:.2f}"/></linearGradient>')
        el = m.group(0)
        el = re.sub(r'fill="#[0-9a-f]{6}" fill-opacity="[\d.]+"', f'fill="url(#{gid})"', el)
        moved.insert(0, el)
        s = s[:m.start()] + s[m.end():]
    if not moved:
        sys.exit(f"{path}: no reflections found")
    w = re.search(r'<rect [^>]*fill="url\(#' + cfg["water"] + r'\)"[^>]*/>', s)
    rng = random.Random(cfg["seed"])
    ripples = []
    lo, hi = cfg["ripples"]
    for _ in range(46):
        y = lo + (hi - lo) * rng.random() ** 1.6
        x = rng.uniform(-40, 1600)
        ripples.append(f'<rect x="{x:.0f}" y="{y:.1f}" width="{rng.uniform(30, 160) * (0.5 + (y - lo) / (hi - lo)):.0f}" height="{1 + (y - lo) / 160:.1f}" '
                       f'rx="1" fill="{cfg["ripple"]}" fill-opacity="{rng.uniform(0.12, 0.3):.2f}"/>')
    block = '<g id="reflections">' + "".join(moved) + "".join(ripples) + "</g>"
    s = s[:w.end()] + block + s[w.end():]
    at = s.find(">", s.find("<svg")) + 1
    s = s[:at] + "<defs>" + "".join(defs) + "</defs>" + s[at:]
    open(path, "w", encoding="utf-8", newline="").write(s)
    print(name, "reflections moved over the water:", len(moved))


if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2])
