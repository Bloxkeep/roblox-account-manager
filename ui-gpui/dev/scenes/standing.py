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

from forest import PINE_GROUP, PINE_TRUNK, edge_fn, mix, pick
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


def standing(rng, h, x, base, H, kind, sun, fill=None, length=0.5, alpha=0.3, shade="#0c0616", grass=True):
    """What sits under and in front of a tree: its cast shadow on the slope and its contact shade (before the tree),
    and the lip of ground with grass over its foot (after)."""
    cw = CROWN[kind] * H
    dx, dy = _unit(x - sun[0], max(40.0, base - sun[1]))      # away from the light, along the ground towards us
    tw = max(1.5, H * 0.025)
    clip = f'clip-path="url(#c_{h["name"]})"'
    L = H * length
    # One long shadow from the foot, narrow at the trunk, as wide as the crown further out, round at its end; its
    # width across the ground foreshortened.
    px, py = -dy, dx * 0.5
    w = cw * 0.5

    def at(a, b):
        return f"{x + dx * L * a + px * b:.1f},{base + dy * L * a + py * b:.1f}"
    shadow = (f"M{at(0, tw)} Q{at(0.2, w * 0.7)} {at(0.5, w)} Q{at(0.95, w * 0.95)} {at(1, 0)} "
              f"Q{at(0.95, -w * 0.95)} {at(0.5, -w)} Q{at(0.2, -w * 0.7)} {at(0, -tw)} Z")
    under = [f'<g {clip}>', f'<path d="{shadow}" fill="{shade}" fill-opacity="{alpha:.2f}"/>',
             f'<ellipse cx="{x:.1f}" cy="{base + 1:.1f}" rx="{tw * 5 + cw * 0.3:.1f}" ry="{max(2, H * 0.02):.1f}" fill="{shade}" fill-opacity="{alpha * 0.8:.2f}"/>',
             f'<ellipse cx="{x:.1f}" cy="{base + 1:.1f}" rx="{tw * 2.6 + cw * 0.12:.1f}" ry="{max(1.4, H * 0.012):.1f}" fill="{shade}" fill-opacity="{alpha * 1.15:.2f}"/>',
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
    over = [f'<g {clip}>', f'<path d="{d}" fill="{fill or "url(#g_" + h["name"] + ")"}"/>']
    for _ in range(rng.randint(5, 9) if grass else 0):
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


# ---- The other pictures: their stamped trees replaced where they stand (each stays in its layer), set into the
# ground found under each foot.

SEATS = {
    # snap: feet put this far under the top of the ground they stand on (trees on a rock grow on its top, not
    # out of its wall). light: where the light comes from; shade: the colour shadows take on that ground; length: a shadow's length
    # for the tree's height (a high or soft light gives short, faint ones); water: fills that are water.
    "aurora": dict(light=(800, 150), shade="#02060c", alpha=0.22, length=0.25, water=["url(#l14)", "url(#l13)"], mirror=800,
                   kinds={"spruce": 3, "gappy": 1.5, "fir": 1, "birch": 1.5, "oval": 1}, keep=0.6),
    "christmas": dict(light=(288, 180), shade="#3c4c78", alpha=0.3, length=0.3, snow=True,
                      kinds={"spruce": 3, "fir": 2, "gappy": 1, "birch": 1.5, "bare": 1.5}, keep=0.6),
    "halong": dict(light=(1120, 400), shade="#06141a", alpha=0.3, length=0.5, snap=(3, 12),
                   kinds={"canopy": 3, "umbrella": 1, "oval": 1}, keep=0.85),
    "mist": dict(light=(448, 240), shade="#1c3a34", alpha=0.14, length=0.35, keep_size=True,
                 kinds={"spruce": 2, "fir": 1.5, "gappy": 1, "oval": 2, "oak": 1.5, "poplar": 1, "birch": 0.6},
                 near_kinds={"spruce": 2, "fir": 2, "gappy": 1}, keep=0.55),
    "winter": dict(light=(992, 340), shade="#7a88b0", alpha=0.35, length=0.35, snow=True,
                   kinds={"spruce": 2, "fir": 1.5, "birch": 2, "bare": 1.5}, keep=0.8),
    "school": dict(light=(272, 200), shade="#2f5a2a", alpha=0.3, length=0.22, leafy=True,
                   kinds={"oak": 3, "oval": 2, "poplar": 1}, dark="#5aa457", lit="#e4f0b0"),
    "skyislands": dict(light=(320, 180), shade="#2a4a24", alpha=0.3, length=0.22, leafy=True,
                       kinds={"oak": 2, "oval": 2, "umbrella": 1}, dark="#467d42", lit="#d8ec9c"),
}


def _geometry(el):
    """A shape's outline alone (for a clip): its tag with only the attributes that place it."""
    tag = re.match(r"<(\w+)", el).group(1)
    keep = re.findall(r'\s(d|x|y|width|height|rx|ry|cx|cy|r|points|transform)="([^"]*)"', el)
    return f"<{tag} " + " ".join(f'{k}="{v}"' for k, v in keep) + "/>"


def _element_at(svg, i):
    return svg[i:svg.find(">", i) + 1]


def _cover(sh):
    """The shapes that can be ground: not the whole-picture overlays (grain, tints)."""
    return [t for t in sh if not (t[1] == "rect" and _whole(t[3]))]


def _whole(rings):
    xs = [p[0] for r in rings for p in r]
    ys = [p[1] for r in rings for p in r]
    return xs and min(xs) <= 0 and max(xs) >= 1600 and min(ys) <= 0 and max(ys) >= 1000


def seat(name, src, dst, seed=11):
    from ground import shapes, inside
    from forest import LEAFY_TRUNK
    cfg = SEATS[name]
    s = open(src, encoding="utf-8").read()
    sh = _cover(shapes(s))
    if cfg.get("leafy"):
        pat = re.compile(r'<g transform="translate\(([-\d.]+),([-\d.]+)\) scale\(([-\d.]+),([-\d.]+)\)">(?:(?!</g>).)*?' + re.escape(LEAFY_TRUNK) + r'.*?</g>', re.S)
    else:
        pat = PINE_GROUP
    groups = list(pat.finditer(s))
    if not groups:
        sys.exit(f"{src}: no stamped trees (give the original picture)")
    trees = [(float(m.group(1)), float(m.group(2)), abs(float(m.group(3)))) for m in groups]
    ys = sorted(t[1] for t in trees)
    ks = sorted(t[2] for t in trees)
    lo, hi = ys[0], ys[-1]
    s_far, s_near = ks[len(ks) // 10], ks[-1]
    big = ks[int(len(ks) * 0.8)]
    rng = random.Random(seed)
    lx, ly = cfg["light"]
    edits = []            # (start, end, text), applied from the end
    # The old stamps' reflections (each stamp flipped about the waterline, see-through): taken out, and given back
    # as the reflection of the tree that now stands there.
    flips = []
    if cfg.get("mirror"):
        fpat = re.compile(r'<g transform="translate\(([-\d.]+),([-\d.]+)\) scale\([-\d.]+,-[\d.]+\)" opacity="([\d.]+)">(?:(?!</g>).)*?' + re.escape(PINE_TRUNK) + r'.*?</g>', re.S)
        for f in fpat.finditer(s):
            flips.append((float(f.group(1)), f.start(), f.end(), f.group(3)))
            edits.append((f.start(), f.end(), ""))
    grounds = {}          # file index of a ground shape holding trees -> its element
    dropped = 0
    for m, (x, y, k) in zip(groups, trees):
        if not cfg.get("leafy") and not (k >= big and k > ks[len(ks) // 2]) and rng.random() > cfg.get("keep", 1.0):
            edits.append((m.start(), m.end(), ""))
            continue
        below = [t for t in sh if t[0] < m.start() and inside((x, y + 3), t[3])]
        top = below[-1] if below else None
        solid = [t for t in below if _solid(s, t)]
        ground = solid[-1] if solid else None
        over = [t for t in sh if t[0] > m.end() and _solid(s, t) and inside((x, y - 3), t[3])]
        if top and top[2] in cfg.get("water", []) and not over:
            edits.append((m.start(), m.end(), ""))       # standing on the water: not a place for a tree
            dropped += 1
            continue
        if ground and cfg.get("snap"):
            from ground import top_edge
            tops = top_edge(ground[3], x - 1, x + 1, 2)
            if tops:
                y = tops[0][1] + rng.uniform(*cfg["snap"])
        near = (y - lo) / max(1, hi - lo)
        if cfg.get("leafy"):
            size = k * rng.uniform(0.9, 1.1)
            d, l = cfg["dark"], cfg["lit"]
            kind = pick(rng, cfg["kinds"])
        else:
            size = (k if cfg.get("keep_size") else s_far + (s_near - s_far) * near) * rng.uniform(0.85, 1.15)
            own = re.findall(r'fill:(#[0-9a-f]{6})', m.group(0))
            d, l = own[1], own[-1]
            kind = pick(rng, cfg.get("near_kinds") if cfg.get("near_kinds") and k >= big else cfg["kinds"])
            if kind not in ("spruce", "fir", "gappy", "bare"):
                size *= 0.8
            if size < 0.3 and kind in ("bare", "birch"):
                kind = "spruce"                 # far off, a bare or birch stem reads as a stick, not a tree
        r, g, b = (int(l[i:i + 2], 16) for i in (1, 3, 5))
        snow = l if 0.2126 * r + 0.7152 * g + 0.0722 * b > 200 else None
        side = 1 if lx > x else -1
        H = 300 * size * HEIGHT[kind]
        body = "".join(tree(kind, rng, x, y, size, side, d, l, 0.45 + 0.35 * near, 0, snow))
        under_t = over_t = ""
        if ground and not over and y < 1000:
            gel = _element_at(s, ground[0])
            grounds[ground[0]] = gel
            h = dict(name=f"s{ground[0]}", deep=cfg["shade"])
            under, ovr = standing(rng, h, x, y, H, kind, (lx, ly), fill=ground[2], length=cfg["length"],
                                  alpha=cfg["alpha"], shade=cfg["shade"], grass=not cfg.get("snow"))
            under_t, over_t = "".join(under), "".join(ovr)
        edits.append((m.start(), m.end(), '<g class="tree">' + under_t + body + over_t + '</g>'))
        for fx, fa, fb, fo in flips:
            if abs(fx - x) < 2:                 # its reflection, where the old one was drawn
                w = cfg["mirror"]
                flipped = re.sub(r'(tc\d+)', r'\1r', body)
                edits = [e for e in edits if e[0] != fa]
                edits.append((fa, fb, f'<g transform="translate(0,{2 * w}) scale(1,-1)" opacity="{fo}">{flipped}</g>'))
    # Each ground holding trees: its outline for the clips, and its body (light towards the light, shade away).
    defs = []
    for i, gel in grounds.items():
        defs.append(f'<clipPath id="c_s{i}">{_geometry(gel)}</clipPath>')
        cx, cy = _centre(sh, i)
        ux, uy = _unit(cx - lx, cy - ly)
        defs.append(f'<linearGradient id="v_s{i}" x1="{0.5 - 0.5 * ux:.2f}" y1="{0.5 - 0.5 * uy:.2f}" x2="{0.5 + 0.5 * ux:.2f}" y2="{0.5 + 0.5 * uy:.2f}">'
                    f'<stop offset="0" stop-color="#ffffff" stop-opacity="0.1"/><stop offset="0.45" stop-color="#ffffff" stop-opacity="0"/>'
                    f'<stop offset="1" stop-color="{cfg["shade"]}" stop-opacity="0.3"/></linearGradient>')
        if not gel.startswith("<rect"):
            geo = _geometry(gel)
            edits.append((i + len(gel), i + len(gel), geo[:-2] + f' fill="url(#v_s{i})"/>'))
    edits.sort(key=lambda e: e[0], reverse=True)
    for a, b, t in edits:
        s = s[:a] + t + s[b:]
    at = s.find(">", s.find("<svg")) + 1
    s = s[:at] + "<defs>" + "".join(defs) + "</defs>" + s[at:]
    open(dst, "w", encoding="utf-8", newline="").write(s)
    print(name, "trees", len(groups), "on water dropped", dropped, "grounds", len(grounds))


def _solid(svg, t):
    """A shape that hides what is behind it: not see-through (an opacity under 0.9), not a band of mist or tint (a
    rectangle painted with a gradient)."""
    el = _element_at(svg, t[0])
    if t[1] == "rect" and "url(" in t[2]:
        return False
    for v in re.findall(r'(?:fill-opacity|opacity)[=:]"?\s*([\d.]+)', el):
        if float(v) < 0.9:
            return False
    return True


def _centre(sh, i):
    for t in sh:
        if t[0] == i:
            pts = [p for r in t[3] for p in r]
            return sum(p[0] for p in pts) / len(pts), sum(p[1] for p in pts) / len(pts)
    return 800, 800


if __name__ == "__main__":
    (seat if sys.argv[1] in SEATS else build)(sys.argv[1], sys.argv[2], sys.argv[3])
