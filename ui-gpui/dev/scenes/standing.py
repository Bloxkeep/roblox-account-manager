# Trees set INTO a scene's hills, not pasted on them: for a picture with a back hill and a front hill on each side,
#   - the back hill's trees are drawn before the front hill, so it hides the feet of those standing behind it;
#   - every tree grows straight up, its foot inside the slope, a lip of the hill's own ground and a few blades of
#     grass in front of its foot, a soft contact shade under it, and its cast shadow lying on the slope away from
#     the light (kept to the hill it falls on);
#   - the hills have body: lit along the edge facing the light, darker into the side turned away;
#   - where a hill meets the water, the water has a lit line and small ripples along the shore.
# Sizes go by distance: lower on a hill is nearer, a foot hidden behind the front hill is farther than that hill.
#
#   python dev/scenes/standing.py sunset ORIGINAL.svg OUT.svg   (ORIGINAL: the scene with its old stamped pines)
import math
import random
import re
import sys

from forest import PINE_GROUP, edge_fn, mix, pick
from trees import tree

# Half the width of a kind's crown, as a part of its height (for its shadow).
CROWN = {"spruce": 0.17, "fir": 0.26, "gappy": 0.24, "umbrella": 0.33, "oak": 0.42, "oval": 0.28, "poplar": 0.12,
         "birch": 0.2, "canopy": 0.5, "bare": 0.25}
HEIGHT = {"spruce": 1.05, "fir": 0.9, "gappy": 1.0, "umbrella": 0.95, "oak": 0.8, "oval": 0.88, "poplar": 1.1,
          "birch": 0.95, "canopy": 0.7, "bare": 0.85}


def _unit(dx, dy):
    n = math.hypot(dx, dy) or 1
    return dx / n, dy / n


def gradient(h):
    """The hill's body: from its lit edge into the side away from the light."""
    (x0, y0), (x1, y1) = h["edge"][0], h["edge"][-1]
    ex, ey = _unit(x1 - x0, y1 - y0)
    nx, ny = -ey, ex
    if ny < 0:                                 # the normal pointing down, into the hill
        nx, ny = -nx, -ny
    mx, my = (x0 + x1) / 2, (y0 + y1) / 2
    L = h["body"]
    return (f'<linearGradient id="g_{h["name"]}" gradientUnits="userSpaceOnUse" x1="{mx:.0f}" y1="{my:.0f}" '
            f'x2="{mx + nx * L:.0f}" y2="{my + ny * L:.0f}">'
            f'<stop offset="0" stop-color="{h["lit"]}"/><stop offset="0.18" stop-color="{h["fill"]}"/>'
            f'<stop offset="1" stop-color="{h["deep"]}"/></linearGradient>')


def shore(rng, h, water_top, light_x):
    """A lit line where the hill's edge meets the water (half of it under the hill, drawn after), and small
    ripples beside it on the water."""
    pts = [p for p in h["edge"] if p[1] >= water_top]
    if len(pts) < 2:
        return []
    d = "M" + " L".join(f"{x:.1f},{y:.1f}" for x, y in pts)
    out = [f'<path d="{d}" fill="none" stroke="{h["shore"]}" stroke-width="5" stroke-opacity="0.35" stroke-linecap="round"/>',
           f'<path d="{d}" fill="none" stroke="{h["shore"]}" stroke-width="2" stroke-opacity="0.55" stroke-linecap="round"/>']
    away = 1 if pts[0][0] < light_x else -1    # the water is on the side of the edge towards the middle
    for _ in range(int(len(pts) * 2.2)):
        i = rng.randrange(len(pts) - 1)
        t = rng.random()
        x = pts[i][0] + (pts[i + 1][0] - pts[i][0]) * t
        y = pts[i][1] + (pts[i + 1][1] - pts[i][1]) * t + rng.uniform(-2, 4)
        w = rng.uniform(8, 26) * (0.5 + (y - water_top) / 400)
        gap = rng.uniform(5, 22)
        x0 = x + away * gap if away > 0 else x - gap - w
        out.append(f'<rect x="{x0:.1f}" y="{y:.1f}" width="{w:.1f}" height="1.6" rx="0.8" fill="{h["shore"]}" fill-opacity="{rng.uniform(0.18, 0.4):.2f}"/>')
    return out


def standing(rng, h, x, base, H, kind, sun):
    """What sits under and in front of a tree: its cast shadow on the slope and its contact shade (before the tree),
    and the lip of ground with grass over its foot (after)."""
    cw = CROWN[kind] * H
    dx, dy = _unit(x - sun[0], max(40.0, base - sun[1]))      # away from the light, along the ground towards us
    tw = max(1.5, H * 0.025)
    clip = f'clip-path="url(#c_{h["name"]})"'
    L = H * 0.5
    # One long shadow from the foot, narrow at the trunk, as wide as the crown further out, round at its end; its
    # width across the ground foreshortened.
    px, py = -dy, dx * 0.5
    w = cw * 0.5

    def at(a, b):
        return f"{x + dx * L * a + px * b:.1f},{base + dy * L * a + py * b:.1f}"
    shadow = (f"M{at(0, tw)} Q{at(0.2, w * 0.7)} {at(0.5, w)} Q{at(0.95, w * 0.95)} {at(1, 0)} "
              f"Q{at(0.95, -w * 0.95)} {at(0.5, -w)} Q{at(0.2, -w * 0.7)} {at(0, -tw)} Z")
    under = [f'<g {clip}>', f'<path d="{shadow}" fill="#0c0616" fill-opacity="0.3"/>',
             f'<ellipse cx="{x:.1f}" cy="{base + 1:.1f}" rx="{tw * 5 + cw * 0.3:.1f}" ry="{max(2, H * 0.02):.1f}" fill="#0c0616" fill-opacity="0.25"/>',
             f'<ellipse cx="{x:.1f}" cy="{base + 1:.1f}" rx="{tw * 2.6 + cw * 0.12:.1f}" ry="{max(1.4, H * 0.012):.1f}" fill="#0c0616" fill-opacity="0.35"/>',
             '</g>']
    # The ground's lip over the foot: a low bumpy mound in the hill's own colour, its top caught by the light,
    # and grass blades standing out of it.
    mw = tw * 4 + cw * 0.35
    mh = max(2.5, H * 0.035)
    top = base - mh
    n = 6
    d = f"M{x - mw:.1f},{base + 3:.1f}"
    for i in range(1, n):
        px = x - mw + 2 * mw * i / n
        bump = math.sin(math.pi * i / n)
        d += f" Q{px - mw / n:.1f},{base - mh * bump * rng.uniform(0.7, 1.3):.1f} {px:.1f},{base - mh * bump * rng.uniform(0.5, 1.0):.1f}"
    d += f" L{x + mw:.1f},{base + 3:.1f} Z"
    over = [f'<g {clip}>', f'<path d="{d}" fill="url(#g_{h["name"]})"/>']
    for _ in range(rng.randint(5, 9)):
        gx = x + rng.uniform(-mw * 0.85, mw * 0.85)
        gy = base - mh * math.sin(math.pi * (gx - x + mw) / (2 * mw)) * 0.7 + 1
        gh = rng.uniform(0.6, 1.4) * max(4, H * 0.06)
        lean = rng.uniform(-0.35, 0.35) * gh
        gw = max(0.7, gh * 0.09)
        over.append(f'<path d="M{gx - gw:.1f},{gy:.1f} Q{gx + lean * 0.3:.1f},{gy - gh * 0.6:.1f} {gx + lean:.1f},{gy - gh:.1f} '
                    f'Q{gx + lean * 0.25 + gw:.1f},{gy - gh * 0.5:.1f} {gx + gw:.1f},{gy:.1f} Z" fill="{h["deep"]}"/>')
    over.append('</g>')
    return under, over


def grow(rng, h, cfg, fedge):
    """Where this hill's trees stand: far (high) to near (low), feet spread back and forth, not in a row."""
    edge = edge_fn(h["edge"])
    spots = []
    tries = 0
    while len(spots) < h["n"] and tries < 6000:
        tries += 1
        x = rng.uniform(*h["x"])
        base = edge(x) + rng.uniform(*h["depth"])
        kind = pick(rng, cfg["kinds"])
        # Distance from how low it stands on its hill; a foot behind the front hill is farther than that hill's top.
        fe = fedge(x) if fedge else 10_000
        hidden = base > fe - 4
        s = cfg["size"](min(base, fe - 4)) * (0.9 if hidden else 1.0) * h.get("near", 1.0) * rng.uniform(0.85, 1.15)
        H = 300 * s * HEIGHT[kind]
        if hidden and base - fe > H * 0.35:     # at most its foot and trunk hidden, not the tree
            continue
        wb = CROWN[kind] * H
        if edge(x - wb * 0.15) > base - 3 or edge(x + wb * 0.15) > base - 3:   # its foot on the slope, not past the edge
            continue
        if any(abs(x - tx) < (wb + tw) * 1.05 and abs(base - tb) < 0.25 * max(H, tH) for tx, tb, tw, tH, *_ in spots):
            continue
        spots.append((x, base, wb, H, s, kind, hidden))
    spots.sort(key=lambda t: t[1])
    out = []
    for x, base, wb, H, s, kind, hidden in spots:
        near = cfg["near"](base)
        dark = mix(cfg["haze"], h["tree_dark"], 0.72 + 0.28 * near)
        lit = mix(cfg["haze"], cfg["lit"], 0.75 + 0.25 * near)
        side = 1 if cfg["sun"][0] > x else -1
        under, over = standing(rng, h, x, base, H, kind, cfg["sun"])
        out += under
        out += tree(kind, rng, x, base, s, side, dark, lit, 0.4 + 0.3 * near, 0)
        out += over
    return out


SCENES = {
    "sunset": dict(
        seed=7,
        sun=(912, 600),
        water_top=735,
        haze="#7a4470",
        lit="#b8705e",
        kinds={"spruce": 2, "fir": 1, "gappy": 1, "oak": 2.5, "oval": 2, "poplar": 1},
        size=lambda y: 0.14 + max(0, y - 600) / 330 * 0.5,
        near=lambda y: min(1, max(0, (y - 600) / 280)),
        # Elements of the back hills drawn after the front ones (their lit band and edge lines): moved back with them.
        back_parts=[r'<path d="M165\.4,632\.8[^>]*fill="#6a3a64"[^>]*/>', r'<path d="M1030\.8,949\.8[^>]*fill="#6a3a64"[^>]*/>',
                    r'<path d="[^"]*" fill="none" stroke="#ffb27e"[^>]*/>'],
        hills=[
            dict(name="bl", layer="back", d_start="M-10,600", fill="#2a1840", lit="#5a2e5a", deep="#1a0d28", shore="#ffcf9a",
                 tree_dark="#170b26", body=330, front="fl", x=(0, 470), depth=(8, 90), n=8,
                 edge=[(-10, 600), (33.8, 605.4), (77.6, 612.6), (121.5, 621.8), (165.4, 632.8), (209.3, 645.8), (253.3, 660.6), (297.4, 677.2), (341.4, 695.8), (385.5, 716.2), (429.6, 738.6), (473.8, 762.8), (518, 788.9), (562.2, 816.9), (606.5, 846.7), (650.8, 878.5), (695.2, 912.1), (739.6, 947.6), (784, 985)]),
            dict(name="br", layer="back", d_start="M992,985", fill="#2a1840", lit="#5a2e5a", deep="#1a0d28", shore="#ffcf9a",
                 tree_dark="#170b26", body=330, front="fr", x=(1230, 1600), depth=(8, 90), n=8,
                 edge=[(992, 985), (1030.8, 949.8), (1069.2, 916.5), (1106.9, 885.1), (1144.2, 855.6), (1180.9, 828), (1217.1, 802.2), (1252.8, 778.4), (1287.9, 756.4), (1322.5, 736.2), (1356.6, 718), (1390.1, 701.7), (1423.1, 687.2), (1455.6, 674.6), (1487.5, 664), (1518.9, 655.1), (1549.8, 648.2), (1580.2, 643.2), (1610, 640)]),
            dict(name="fl", layer="front", d_start="M-10,740", fill="#22132f", lit="#46244e", deep="#140a1e", shore="#ffb27e",
                 tree_dark="#120820", body=240, near=1.1, x=(10, 250), depth=(14, 46), n=2,
                 edge=[(-10, 740), (28.3, 744), (67.1, 750.2), (106.5, 758.7), (146.4, 769.4), (186.9, 782.4), (227.9, 797.5), (269.5, 815), (311.6, 834.7), (354.3, 856.6), (397.6, 880.8), (441.3, 907.2), (485.7, 935.9), (530.6, 966.8), (576, 1000)]),
            dict(name="fr", layer="front", d_start="M1184,1000", fill="#22132f", lit="#46244e", deep="#140a1e", shore="#ffb27e",
                 tree_dark="#120820", body=240, near=1.1, x=(1430, 1595), depth=(14, 46), n=2,
                 edge=[(1184, 1000), (1215.9, 969.6), (1247.5, 941.2), (1279, 914.9), (1310.2, 890.6), (1341.2, 868.4), (1372, 848.2), (1402.5, 830), (1432.8, 813.9), (1462.9, 799.8), (1492.8, 787.8), (1522.4, 777.8), (1551.8, 769.8), (1581, 763.9), (1610, 760)]),
        ],
    ),
}


def build(name, src, dst):
    cfg = SCENES[name]
    rng = random.Random(cfg["seed"])
    s = open(src, encoding="utf-8").read()
    first_stamp = PINE_GROUP.search(s)
    if not first_stamp:
        sys.exit(f"{src}: no stamped pines (give the original picture)")
    s = s[:first_stamp.start()] + "<!--front-trees-->" + s[first_stamp.start():]
    s = PINE_GROUP.sub("", s)
    hills = {h["name"]: h for h in cfg["hills"]}
    defs = []
    for h in cfg["hills"]:
        m = re.search(r'<path d="(' + re.escape(h["d_start"]) + r'[^"]*)" fill="' + re.escape(h["fill"]) + r'"', s)
        if not m:
            sys.exit(f"{name}: hill {h['name']} not found")
        h["d"] = m.group(1)
        s = s[:m.start()] + f'<path d="{h["d"]}" fill="url(#g_{h["name"]})"' + s[m.end():]
        defs.append(gradient(h))
        defs.append(f'<clipPath id="c_{h["name"]}"><path d="{h["d"]}"/></clipPath>')
    # The back hills' own parts drawn after the front hills go back with them.
    moved = []
    for pat in cfg["back_parts"]:
        for m in list(re.finditer(pat, s))[::-1]:
            moved.insert(0, m.group(0))
            s = s[:m.start()] + s[m.end():]
    first_front = min(s.find(f'<path d="{h["d"]}"') for h in cfg["hills"] if h["layer"] == "front")
    first_back = min(s.find(f'<path d="{h["d"]}"') for h in cfg["hills"] if h["layer"] == "back")
    back_trees, front_trees, shores = [], [], []
    for h in cfg["hills"]:
        if h["layer"] == "back":
            shores += shore(rng, h, cfg["water_top"], cfg["sun"][0])
    for h in cfg["hills"]:
        fe = edge_fn(hills[h["front"]]["edge"]) if h.get("front") else None
        (back_trees if h["layer"] == "back" else front_trees).extend(grow(rng, h, cfg, fe))
    s = (s[:first_back] + '<g id="shore">' + "".join(shores) + '</g>' + s[first_back:first_front]
         + "".join(moved) + '<g id="back-trees">' + "".join(back_trees) + '</g>' + s[first_front:])
    s = s.replace("<!--front-trees-->", '<g id="front-trees">' + "".join(front_trees) + '</g>', 1)
    at = s.find(">", s.find("<svg")) + 1
    s = s[:at] + "<defs>" + "".join(defs) + "</defs>" + s[at:]
    open(dst, "w", encoding="utf-8", newline="").write(s)
    print(name, "back trees", sum(1 for t in back_trees if t.startswith('<g clip')) // 2,
          "front trees", sum(1 for t in front_trees if t.startswith('<g clip')) // 2)


if __name__ == "__main__":
    build(sys.argv[1], sys.argv[2], sys.argv[3])
