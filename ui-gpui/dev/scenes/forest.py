# The trees of the theme pictures, put back by the rules a real slope keeps: each stands on its hill's ground (never
# past the hill's edge, over water or air), the nearer (lower in the picture) the bigger, darker and sharper, the
# farther the smaller and paler in the haze; a mix of kinds fitting the place, each tree its own (trees.py), lit on
# the side facing the light with its shadow on the other. Replaces the one stamped pine (the group whose trunk is
# PINE_TRUNK) the old pictures repeated everywhere.
#
#   python dev/scenes/forest.py SCENE.svg   (the scene's setup is in SCENES below)
import math
import random
import re
import sys

from trees import tree

PINE_TRUNK = 'M -6,0 L -3,-90.0 L 3,-90.0 L 6,0 Z'
PINE_GROUP = re.compile(r'<g transform="translate\(([-\d.]+),([-\d.]+)\) scale\(([-\d.]+),([-\d.]+)\)">(?:(?!</g>).)*?' + re.escape(PINE_TRUNK) + r'.*?</g>', re.S)
OURS = re.compile(r'<g id="pines">.*?</g><!--/pines-->', re.S)


def hexrgb(c):
    return tuple(int(c[i:i + 2], 16) for i in (1, 3, 5))


def mix(a, b, t):  # noqa: F811
    a, b = hexrgb(a), hexrgb(b)
    return "#%02x%02x%02x" % tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def edge_fn(pts):
    """The top of a hill along x, from its edge's points (x rising or falling)."""
    pts = sorted(pts)

    def f(x):
        if x <= pts[0][0]:
            return pts[0][1]
        for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
            if x0 <= x <= x1:
                return y0 + (y1 - y0) * (x - x0) / (x1 - x0)
        return pts[-1][1]
    return f


def pick(rng, kinds):
    """A kind from {kind: weight}."""
    r = rng.uniform(0, sum(kinds.values()))
    for k, w in kinds.items():
        r -= w
        if r <= 0:
            return k
    return k


def place(rng, hill, front, n, light_x, haze, cfg):
    """Pines along one hill: (x range, depth into the hill, size by how low), drawn far (high) to near (low)."""
    edge = edge_fn(hill["edge"])
    fedge = edge_fn(front["edge"]) if front else (lambda x: 10_000)
    trees = []
    tries = 0
    while len(trees) < n and tries < 4000:
        tries += 1
        x = rng.uniform(*hill["x"])
        top = edge(x)
        d = rng.uniform(*hill["depth"])
        base = top + d
        if base > fedge(x) - 6:                # under the hill in front: it would stand in its ground
            continue
        s = cfg["size"](base) * rng.uniform(0.85, 1.12)
        wb = 70 * s
        # Its whole foot on the hill: both sides of the trunk on the ground, not past the edge.
        if edge(x - wb * 0.3) > base - 2 or edge(x + wb * 0.3) > base - 2:
            continue
        if any(abs(x - tx) < (wb + 70 * ts) * 0.55 and abs(base - tb) < 60 * max(s, ts) for tx, tb, ts in trees):
            continue
        trees.append((x, base, s))
    trees.sort(key=lambda t: t[1])
    out = []
    for x, base, s in trees:
        near = cfg["near"](base)               # 0 far … 1 near
        dark = mix(haze, cfg["dark"], 0.72 + 0.28 * near)
        lit = mix(haze, cfg["lit"], 0.75 + 0.25 * near)
        side = 1 if light_x > x else -1
        kind = pick(rng, cfg["kinds"])
        out += tree(kind, rng, x, base, s, side, dark, lit, 0.4 + 0.3 * near, 0.18 + 0.3 * near)
    return out


SCENES = {
    # (Sunset is now built by standing.py: trees set into its hills, the front hill hiding the back ones' feet.)
    # Sunset: sun at (912, 600) low behind the lake; two hills each side, the back one (#2a1840) and the front one
    # (#22132f). Lower in the picture is nearer the viewer.
    "scene-sunset.svg": dict(
        seed=7,
        light_x=912,
        haze="#7a4470",
        dark="#170b26",
        lit="#b8705e",
        kinds={"spruce": 2, "fir": 1, "gappy": 1, "oak": 2.5, "oval": 2, "poplar": 1},
        size=lambda y: 0.16 + max(0, y - 600) / 330 * 0.62,
        near=lambda y: min(1, max(0, (y - 600) / 280)),
        hills=[
            (dict(edge=[(-10, 600), (33.8, 605.4), (77.6, 612.6), (121.5, 621.8), (165.4, 632.8), (209.3, 645.8), (253.3, 660.6), (297.4, 677.2), (341.4, 695.8), (385.5, 716.2), (429.6, 738.6), (473.8, 762.8), (518, 788.9), (562.2, 816.9), (606.5, 846.7), (650.8, 878.5), (695.2, 912.1), (739.6, 947.6), (784, 985)], x=(0, 440), depth=(8, 70)),
             dict(edge=[(-10, 740), (28.3, 744), (67.1, 750.2), (106.5, 758.7), (146.4, 769.4), (186.9, 782.4), (227.9, 797.5), (269.5, 815), (311.6, 834.7), (354.3, 856.6), (397.6, 880.8), (441.3, 907.2), (485.7, 935.9), (530.6, 966.8), (576, 1000)]), 7),
            (dict(edge=[(-10, 740), (28.3, 744), (67.1, 750.2), (106.5, 758.7), (146.4, 769.4), (186.9, 782.4), (227.9, 797.5), (269.5, 815)], x=(10, 230), depth=(14, 40)), None, 2),
            (dict(edge=[(992, 985), (1030.8, 949.8), (1069.2, 916.5), (1106.9, 885.1), (1144.2, 855.6), (1180.9, 828), (1217.1, 802.2), (1252.8, 778.4), (1287.9, 756.4), (1322.5, 736.2), (1356.6, 718), (1390.1, 701.7), (1423.1, 687.2), (1455.6, 674.6), (1487.5, 664), (1518.9, 655.1), (1549.8, 648.2), (1580.2, 643.2), (1610, 640)], x=(1250, 1600), depth=(8, 70)),
             dict(edge=[(1184, 1000), (1215.9, 969.6), (1247.5, 941.2), (1279, 914.9), (1310.2, 890.6), (1341.2, 868.4), (1372, 848.2), (1402.5, 830), (1432.8, 813.9), (1462.9, 799.8), (1492.8, 787.8), (1522.4, 777.8), (1551.8, 769.8), (1581, 763.9), (1610, 760)]), 7),
            (dict(edge=[(1402.5, 830), (1432.8, 813.9), (1462.9, 799.8), (1492.8, 787.8), (1522.4, 777.8), (1551.8, 769.8), (1581, 763.9), (1610, 760)], x=(1420, 1595), depth=(14, 40)), None, 2),
        ],
    ),
}


def main(path):
    name = path.replace("\\", "/").rsplit("/", 1)[-1]
    cfg = SCENES[name]
    s = open(path, encoding="utf-8").read()
    rng = random.Random(cfg["seed"])
    trees = []
    for hill, front, n in cfg["hills"]:
        trees += place(rng, hill, front, n, cfg["light_x"], cfg["haze"], cfg)
    block = '<g id="pines">' + "".join(trees) + '</g><!--/pines-->'
    if OURS.search(s):
        s = OURS.sub(lambda m: block, s, count=1)
    else:
        first = PINE_GROUP.search(s)
        if not first:
            sys.exit(f"{name}: no stamped pines and none of ours")
        at = first.start()
        s = PINE_GROUP.sub("", s)
        s = s[:at] + block + s[at:]
    open(path, "w", encoding="utf-8", newline="").write(s)
    print(name, "trees placed")


def in_place(path, light_x, kinds, keep=1.0, seed=11, moves=None, keep_size=False, near_kinds=None):
    """Each stamped pine replaced where it is (so it stays in its layer, between the shapes drawn before and after it)
    by a tree of its own of one of `kinds` ({kind: weight}), or by nothing (`keep`: the part of them kept; the big
    near ones always are). Its size from how low it stands (the scene's own smallest and largest stamps, the higher
    the smaller) or, `keep_size`, its stamp's; its colours the stamp's own (a scene in layers of haze gave each
    layer's its layer's colours), lit on the side facing `light_x`. `moves`: {(x, y): (x, y)} for stamps standing
    where nothing holds them (on water), put on ground."""
    s = open(path, encoding="utf-8").read()
    groups = [m for m in PINE_GROUP.finditer(s)]
    if not groups:
        sys.exit(path + ": no stamped pines")
    trees = [(float(m.group(1)), float(m.group(2)), abs(float(m.group(3)))) for m in groups]
    ys = sorted(t[1] for t in trees)
    ks = sorted(t[2] for t in trees)
    lo, hi = ys[0], ys[-1]
    s_far, s_near = ks[len(ks) // 10], ks[-1]
    big = ks[int(len(ks) * 0.8)]
    rng = random.Random(seed)
    out, at, n = [], 0, 0
    for m, (x, y, k) in zip(groups, trees):
        out.append(s[at:m.start()])
        at = m.end()
        if not (k >= big and k > ks[len(ks) // 2]) and rng.random() > keep:
            continue
        if moves and (round(x), round(y)) in moves:
            x, y = moves[(round(x), round(y))]
        near = (y - lo) / max(1, hi - lo)
        size = (k if keep_size else s_far + (s_near - s_far) * near) * rng.uniform(0.85, 1.15)
        own = re.findall(r'fill:(#[0-9a-f]{6})', m.group(0))
        d, l = own[1], own[-1]   # the stamp: trunk, the tiers, then each tier's lit side
        r, g, b = hexrgb(l)
        snow = l if 0.2126 * r + 0.7152 * g + 0.0722 * b > 200 else None   # a stamp lit in white was a snowy pine
        side = 1 if light_x > x else -1
        kind = pick(rng, near_kinds if near_kinds and k >= big else kinds)
        if kind not in ("spruce", "fir", "gappy", "bare"):
            size *= 0.8                        # a leafy crown is far wider than a pine of the same height
        out.append('<g class="tree">' + "".join(tree(kind, rng, x, y, size, side, d, l, 0.45 + 0.35 * near, 0.15 + 0.25 * near, snow)) + '</g>')
        n += 1
    out.append(s[at:])
    open(path, "w", encoding="utf-8", newline="").write("".join(out))
    print(path.rsplit("/", 1)[-1], "trees:", n, "of", len(trees), "sizes", round(s_far, 2), round(s_near, 2))

LEAFY_TRUNK = 'M -11,0 C -7,-75.0 -9,-120.0 -26,-165.0'


def restamp_leafy(path, light_x, kinds, dark, lit, seed=5):
    """The one stamped leafy tree (trunk LEAFY_TRUNK, the same crown at every size) replaced where it stands by
    trees of their own, of `kinds`, as tall as the stamp was (its scale), in the picture's own greens."""
    s = open(path, encoding="utf-8").read()
    pat = re.compile(r'<g transform="translate\(([-\d.]+),([-\d.]+)\) scale\(([-\d.]+),([-\d.]+)\)">(?:(?!</g>).)*?' + re.escape(LEAFY_TRUNK) + r'.*?</g>', re.S)
    rng = random.Random(seed)
    out, at, n = [], 0, 0
    for m in pat.finditer(s):
        x, y, k = float(m.group(1)), float(m.group(2)), abs(float(m.group(3)))
        out.append(s[at:m.start()])
        at = m.end()
        side = 1 if light_x > x else -1
        kind = pick(rng, kinds)
        out.append('<g class="tree">' + "".join(tree(kind, rng, x, y, k * rng.uniform(0.9, 1.1), side, dark, lit, 0.75, 0.2)) + '</g>')
        n += 1
    out.append(s[at:])
    open(path, "w", encoding="utf-8", newline="").write("".join(out))
    print(path.rsplit("/", 1)[-1], "leafy trees:", n)


if __name__ == "__main__":
    main(sys.argv[1])
