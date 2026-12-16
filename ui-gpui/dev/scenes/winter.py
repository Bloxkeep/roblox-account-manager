# Winter (theme "winter"): a birch wood in snow, after Dribbble shot 25427544 "Winter landscape" (tall birch trunks
# with dark marks at both sides and far behind, dark rocks under thick snow caps, warm light at the top, blue
# shadows on the snow, thin drooping twigs, a pair of pink toadstools, dry grass and a few orange leaves).
# Writes scene-winter.svg (1600 x 1000).
import math, random, sys, os

sys.path.insert(0, os.path.dirname(__file__))
from kit import Svg, smooth  # noqa: E402

W, H = 1600, 1000
rnd = random.Random(5)
s = Svg(W, H)
s.grain("grain", tint=(1, 1, 1), strength=0.32, freq=1.3)
s.grain("grainD", tint=(0.1, 0.12, 0.2), strength=0.3, freq=1.2, seed=7)

# ── Light: warm at the top, cool lower down ──
s.lin("sky", [(0, "#f6cfa3", 1), (0.22, "#f3e2cf", 1), (0.5, "#dfe4f3", 1), (1, "#c9d2ea", 1)])
s.add(f'<rect width="{W}" height="{H}" fill="url(#sky)"/>')
s.rad("sun", [(0, "#fff3dc", 0.9), (1, "#fff3dc", 0)], units="userSpaceOnUse", cx=760, cy=-40, r=520)
s.add(f'<rect width="{W}" height="520" fill="url(#sun)"/>')


def trunk(x, top, bot, w, col, mark, grain=None, lit="#f7e6d2", lean=0.0, marks=True, seed=0):
    r = random.Random(seed)
    xb = x + lean * (bot - top)
    d = f"M{x - w / 2:.1f},{top:.1f} L{x + w / 2:.1f},{top:.1f} L{xb + w / 2 * 1.08:.1f},{bot:.1f} L{xb - w / 2 * 1.08:.1f},{bot:.1f} Z"
    g = f' filter="url(#{grain})"' if grain else ""
    s.add(f'<path d="{d}" fill="{col}"{g}/>')
    # Lit edge on the side toward the light.
    s.add(f'<path d="M{x + w * 0.22:.1f},{top:.1f} L{x + w / 2:.1f},{top:.1f} L{xb + w / 2 * 1.08:.1f},{bot:.1f} L{xb + w * 0.25:.1f},{bot:.1f} Z" fill="{lit}" opacity="0.35"/>')
    if not marks:
        return
    y = top + r.uniform(10, 40)
    while y < bot - 10:
        u = (y - top) / (bot - top)
        cx = x + lean * (y - top) + r.uniform(-0.3, 0.3) * w
        mw = w * r.uniform(0.25, 0.6)
        mh = max(2, w * r.uniform(0.06, 0.14))
        side = r.choice([-1, 1])
        ex = x + lean * (y - top) + side * w / 2 * 1.02
        # A dark mark: a flat triangle from the edge, or a thin dash in the bark.
        if r.random() < 0.6:
            s.add(f'<path d="M{ex:.1f},{y - mh:.1f} L{ex - side * mw:.1f},{y:.1f} L{ex:.1f},{y + mh * 0.6:.1f} Z" fill="{mark}"/>')
        else:
            s.add(f'<path d="M{cx - mw / 2:.1f},{y:.1f} Q{cx:.1f},{y - mh * 1.2:.1f} {cx + mw / 2:.1f},{y:.1f} Q{cx:.1f},{y - mh * 0.3:.1f} {cx - mw / 2:.1f},{y:.1f} Z" fill="{mark}"/>')
        y += r.uniform(28, 70) * (0.6 + w / 80)


def twigs(x, y, n, ln, col, seed, a=0.8):
    """A weeping birch branch: a thin limb out from the trunk, fine strands hanging from along it."""
    r = random.Random(seed)
    for side in (-1, 1):
        reach = ln * r.uniform(0.5, 0.9)
        y0 = y + r.uniform(-20, 20)
        x1, y1 = x + side * reach, y0 + reach * 0.25
        s.add(f'<path d="M{x:.0f},{y0:.0f} Q{x + side * reach * 0.5:.0f},{y0 - reach * 0.2:.0f} {x1:.0f},{y1:.0f}" fill="none" stroke="{col}" stroke-width="2" opacity="{a}"/>')
        for i in range(n):
            u = (i + 1) / (n + 1)
            sx = x + side * reach * u
            sy = y0 - reach * 0.2 * 4 * u * (1 - u) * 0.5 + reach * 0.25 * u * u
            drop = ln * r.uniform(0.4, 1.0) * (0.5 + u)
            sway = side * r.uniform(2, 10)
            s.add(f'<path d="M{sx:.0f},{sy:.0f} Q{sx + sway:.0f},{sy + drop * 0.5:.0f} {sx + sway * 0.4:.0f},{sy + drop:.0f}" fill="none" stroke="{col}" stroke-width="1.1" opacity="{a * 0.85}"/>')


_clip = [0]


def mound(pts, col, cap, capdrop, seed, lit="#fbe9d4"):
    """A dark rock under a thick snow cap: the cap is the rock's own top, cut off by a lumpy line lower down."""
    _clip[0] += 1
    cid = f"rock{_clip[0]}"
    d = smooth(pts)
    s.defs.append(f'<clipPath id="{cid}"><path d="{d}"/></clipPath>')
    s.add(f'<path d="{d}" fill="{col}" filter="url(#grainD)"/>')
    xs = [p[0] for p in pts]
    ys = [p[1] for p in pts]
    x0, x1, ytop = min(xs) - 10, max(xs) + 10, min(ys)
    r = random.Random(seed)
    n = 9
    edge = []
    for i in range(n + 1):
        x = x0 + (x1 - x0) * i / n
        edge.append((x, ytop + capdrop * (0.75 + 0.5 * r.random()) + capdrop * 0.9 * (2 * abs(i / n - 0.5)) ** 2))
    lower = " ".join(f"Q{(edge[i][0] + edge[i + 1][0]) / 2:.0f},{max(edge[i][1], edge[i + 1][1]) + capdrop * 0.35:.0f} {edge[i + 1][0]:.0f},{edge[i + 1][1]:.0f}" for i in range(n))
    capd = f"M{x0:.0f},{ytop - 60:.0f} L{x1:.0f},{ytop - 60:.0f} L{edge[-1][0]:.0f},{edge[-1][1]:.0f} " + " ".join(
        f"Q{(edge[i][0] + edge[i - 1][0]) / 2:.0f},{max(edge[i][1], edge[i - 1][1]) + capdrop * 0.35:.0f} {edge[i - 1][0]:.0f},{edge[i - 1][1]:.0f}" for i in range(n, 0, -1)) + " Z"
    s.add(f'<g clip-path="url(#{cid})"><path d="{capd}" fill="{cap}" filter="url(#grain)"/>'
          f'<path d="M{x0:.0f},{ytop + 8:.0f} L{x1:.0f},{ytop + 8:.0f}" stroke="{lit}" stroke-width="22" opacity="0.7"/></g>')
    # The cap's soft overhang past the rock's sides.
    s.add(f'<path d="M{x0 - 4:.0f},{ytop + capdrop * 0.9:.0f} Q{x0 + 10:.0f},{ytop - 6:.0f} {(x0 + x1) / 2:.0f},{ytop - 10:.0f} Q{x1 - 10:.0f},{ytop - 6:.0f} {x1 + 4:.0f},{ytop + capdrop * 0.9:.0f} Q{(x0 + x1) / 2:.0f},{ytop + capdrop * 0.3:.0f} {x0 - 4:.0f},{ytop + capdrop * 0.9:.0f} Z" fill="{cap}" opacity="0.0"/>')


# ── Far wood: pale trunks in the light ──
for i in range(26):
    x = rnd.uniform(-20, 1620)
    trunk(x, -20, rnd.uniform(560, 640), rnd.uniform(8, 18), "#d6dcec", "#aab3cc", marks=True, seed=100 + i)
s.add(f'<path d="{smooth([(-20, 600), (200, 560), (420, 590), (700, 548), (980, 580), (1240, 545), (1620, 575), (1620, 700), (-20, 700)])}" fill="#e9eef8"/>')
s.add(f'<path d="{smooth([(-20, 640), (300, 610), (640, 636), (900, 600), (1200, 630), (1620, 605), (1620, 720), (-20, 720)])}" fill="#dfe6f4"/>')

# ── Mid wood: trunks with drooping twigs ──
for i, x in enumerate([180, 330, 560, 1010, 1180, 1420]):
    top = -20
    bot = rnd.uniform(650, 700)
    w = rnd.uniform(18, 28)
    trunk(x, top, bot, w, "#c4cadb", "#4a5163", seed=200 + i)
    twigs(x, rnd.uniform(60, 220), 9, 120, "#5d6478", 300 + i, 0.6)

# ── Dark rocks under snow ──
mound([(60, 760), (40, 560), (120, 470), (260, 450), (360, 520), (390, 640), (380, 760)], "#2d3242", "#eef2fa", 70, 1)
mound([(300, 760), (320, 600), (400, 520), (520, 500), (600, 560), (630, 680), (620, 760)], "#363c4f", "#f1f4fb", 60, 2)
mound([(1080, 770), (1100, 610), (1190, 520), (1340, 490), (1470, 540), (1530, 640), (1520, 770)], "#2d3242", "#eef2fa", 76, 3)
mound([(860, 760), (880, 660), (960, 610), (1060, 620), (1110, 690), (1100, 760)], "#3a4053", "#f3f6fc", 48, 4)
mound([(560, 690), (580, 640), (640, 615), (700, 630), (720, 690)], "#2f3546", "#eef2fa", 26, 5)

# ── The snow ground, its blue shadows and the light lying across it ──
s.lin("snow", [(0, "#f4f6fc", 1), (1, "#e2e8f5", 1)])
s.add(f'<path d="{smooth([(-20, 720), (240, 700), (520, 712), (800, 694), (1060, 714), (1340, 700), (1620, 716), (1620, 1020), (-20, 1020)])}" fill="url(#snow)" filter="url(#grain)"/>')
for (x, y, rx, ry) in [(260, 760, 260, 22), (700, 812, 320, 26), (1160, 780, 280, 22), (980, 900, 380, 30), (360, 930, 300, 26)]:
    s.add(f'<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry}" fill="#cdd6ec" opacity="0.75"/>')
s.lin("shaft", [(0, "#fff4e4", 0), (0.25, "#fff4e4", 0.32), (1, "#fff4e4", 0.12)])
for (x1, x2) in [(520, 760), (900, 1060), (1240, 1380)]:
    s.add(f'<path d="M{x1},{720} L{x2},{720} L{x2 + 260},{1000} L{x1 + 140},{1000} Z" fill="url(#shaft)"/>')
# Snow pillows here and there.
for (x, y, r_) in [(820, 790, 46), (1330, 860, 70), (230, 880, 54), (560, 950, 40)]:
    s.add(f'<ellipse cx="{x}" cy="{y + r_ * 0.35:.0f}" rx="{r_ * 1.5:.0f}" ry="{r_ * 0.28:.0f}" fill="#c3cde6" opacity="0.8"/>')
    s.add(f'<path d="M{x - r_ * 1.25:.0f},{y + r_ * 0.35:.0f} Q{x - r_:.0f},{y - r_ * 0.7:.0f} {x:.0f},{y - r_ * 0.75:.0f} Q{x + r_:.0f},{y - r_ * 0.7:.0f} {x + r_ * 1.25:.0f},{y + r_ * 0.35:.0f} Z" fill="#f3f6fc" filter="url(#grain)"/>')
    s.add(f'<path d="M{x - r_ * 0.6:.0f},{y - r_ * 0.45:.0f} Q{x:.0f},{y - r_ * 0.85:.0f} {x + r_ * 0.4:.0f},{y - r_ * 0.6:.0f}" fill="none" stroke="#fff1de" stroke-width="5" stroke-linecap="round" opacity="0.8"/>')

# ── Two pink toadstools, a sprig of holly ──
def toad(x, y, r_, stem):
    s.add(f'<ellipse cx="{x}" cy="{y + stem}" rx="{r_ * 0.8:.0f}" ry="{r_ * 0.14:.0f}" fill="#c3cde6"/>')
    s.add(f'<path d="M{x - r_ * 0.16:.0f},{y + stem:.0f} Q{x - r_ * 0.22:.0f},{y + stem * 0.4:.0f} {x - r_ * 0.13:.0f},{y:.0f} L{x + r_ * 0.13:.0f},{y:.0f} Q{x + r_ * 0.24:.0f},{y + stem * 0.4:.0f} {x + r_ * 0.18:.0f},{y + stem:.0f} Z" fill="#eef1f8" filter="url(#grain)"/>')
    s.add(f'<path d="M{x - r_ * 0.14:.0f},{y + 6:.0f} L{x + r_ * 0.14:.0f},{y + 6:.0f} L{x + r_ * 0.16:.0f},{y + r_ * 0.3:.0f} L{x - r_ * 0.15:.0f},{y + r_ * 0.3:.0f} Z" fill="#c8cfe0"/>')
    s.add(f'<path d="M{x - r_:.0f},{y + 4:.0f} Q{x - r_ * 0.95:.0f},{y - r_ * 0.62:.0f} {x:.0f},{y - r_ * 0.66:.0f} Q{x + r_ * 0.95:.0f},{y - r_ * 0.62:.0f} {x + r_:.0f},{y + 4:.0f} Q{x:.0f},{y + r_ * 0.16:.0f} {x - r_:.0f},{y + 4:.0f} Z" fill="#ec6fae" filter="url(#grain)"/>')
    s.add(f'<path d="M{x - r_ * 0.92:.0f},{y - r_ * 0.05:.0f} Q{x - r_ * 0.7:.0f},{y - r_ * 0.62:.0f} {x:.0f},{y - r_ * 0.66:.0f} Q{x + r_ * 0.7:.0f},{y - r_ * 0.62:.0f} {x + r_ * 0.92:.0f},{y - r_ * 0.05:.0f} Q{x + r_ * 0.5:.0f},{y - r_ * 0.3:.0f} {x + r_ * 0.25:.0f},{y - r_ * 0.2:.0f} Q{x:.0f},{y - r_ * 0.36:.0f} {x - r_ * 0.3:.0f},{y - r_ * 0.18:.0f} Q{x - r_ * 0.6:.0f},{y - r_ * 0.32:.0f} {x - r_ * 0.92:.0f},{y - r_ * 0.05:.0f} Z" fill="#f6f8fd"/>')
    r = random.Random(int(x))
    for i in range(16):
        a = r.uniform(math.pi * 1.08, math.pi * 1.92)
        d = r.uniform(0.3, 0.9)
        s.add(f'<circle cx="{x + math.cos(a) * r_ * d:.1f}" cy="{y + 2 + math.sin(a) * r_ * 0.55 * d:.1f}" r="{r_ * 0.035:.1f}" fill="#ffffff"/>')
    s.add(f'<path d="M{x - r_ * 0.98:.0f},{y + 5:.0f} Q{x:.0f},{y + r_ * 0.2:.0f} {x + r_ * 0.98:.0f},{y + 5:.0f}" fill="none" stroke="#3f4459" stroke-width="{r_ * 0.07:.1f}" stroke-linecap="round"/>')


toad(1270, 730, 120, 120)
toad(1150, 800, 62, 60)
for i in range(5):
    a = -math.pi / 2 + (i - 2) * 0.5
    x, y = 1350 + math.cos(a) * 34, 845 + math.sin(a) * 34
    s.add(f'<path d="M1350,860 L{x:.0f},{y:.0f}" stroke="#3b5d3c" stroke-width="2"/>')
    s.add(f'<ellipse cx="{x:.0f}" cy="{y:.0f}" rx="10" ry="5" transform="rotate({math.degrees(a):.0f} {x:.0f} {y:.0f})" fill="#2f6a43"/>')
for (x, y) in [(1346, 836), (1357, 840), (1352, 828)]:
    s.add(f'<circle cx="{x}" cy="{y}" r="5" fill="#d2343d"/>')

# ── Near trunks at both sides, darker, with twigs hanging ──
for x, w, seed, lean in [(40, 92, 11, 0.0), (175, 54, 12, 0.01), (1500, 70, 13, 0.0), (1600, 110, 14, -0.01), (1380, 40, 15, 0.0)]:
    trunk(x, -30, 1020, w, "#a0a7bd", "#262b39", grain="grainD", lit="#f3dfc8", lean=lean, seed=seed)
twigs(175, 40, 12, 160, "#3a4053", 21, 0.7)
twigs(1380, 20, 12, 180, "#3a4053", 22, 0.7)
twigs(1500, 120, 10, 140, "#3a4053", 23, 0.7)

# ── Dry grass and fallen leaves ──
for i in range(40):
    x, y = rnd.uniform(120, 1480), rnd.uniform(740, 990)
    n = rnd.randint(3, 6)
    ln = 8 + (y - 700) / 22
    for j in range(n):
        a = -math.pi / 2 + (j - n / 2) * 0.22
        s.add(f'<path d="M{x + j * 2:.0f},{y:.0f} L{x + j * 2 + math.cos(a) * ln:.0f},{y + math.sin(a) * ln:.0f}" stroke="#4c5266" stroke-width="1.6" stroke-linecap="round"/>')
for i in range(26):
    x, y = rnd.uniform(140, 1460), rnd.uniform(740, 990)
    sz = 5 + (y - 700) / 40
    s.add(f'<ellipse cx="{x:.0f}" cy="{y:.0f}" rx="{sz:.1f}" ry="{sz * 0.4:.1f}" transform="rotate({rnd.uniform(-40, 40):.0f} {x:.0f} {y:.0f})" fill="{rnd.choice(["#eaa66c", "#f0b980", "#e59157"])}"/>')

s.save(sys.argv[1] if len(sys.argv) > 1 else "scene-winter.svg")
