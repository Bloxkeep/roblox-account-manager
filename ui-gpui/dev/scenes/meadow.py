# Meadow (theme "meadow"): rolling fields seen from a hill, after the layout of Dribbble shot 21265511 "Spring fields"
# (wind-streak sky, light shafts across patchwork fields, a stream, grain-shaded trees, a cottage, wild grass in the
# corner). Writes scene-meadow.svg (1600 x 1000) for Inkscape to open, check and export.
import math, random, sys

W, H = 1600, 1000
rnd = random.Random(7)
out = []
defs = []


def add(s):
    out.append(s)


def P(pts, close=True):
    d = "M" + " L".join(f"{x:.1f},{y:.1f}" for x, y in pts)
    return d + (" Z" if close else "")


def smooth(pts, close=True):
    """Catmull-Rom through the points, as cubic Béziers."""
    n = len(pts)
    seq = pts + pts[:3] if close else [pts[0]] + pts + [pts[-1]]
    d = f"M{seq[1][0]:.1f},{seq[1][1]:.1f}" if close else f"M{pts[0][0]:.1f},{pts[0][1]:.1f}"
    rng = range(n) if close else range(n - 1)
    for i in rng:
        p0, p1, p2, p3 = seq[i], seq[i + 1], seq[i + 2], seq[i + 3]
        c1 = (p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6)
        d += f" C{c1[0]:.1f},{c1[1]:.1f} {c2[0]:.1f},{c2[1]:.1f} {p2[0]:.1f},{p2[1]:.1f}"
    return d + (" Z" if close else "")


def lin(id, stops, x1=0, y1=0, x2=0, y2=1, units="objectBoundingBox"):
    s = "".join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"/>' for o, c, a in stops)
    defs.append(f'<linearGradient id="{id}" gradientUnits="{units}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">{s}</linearGradient>')


def rad(id, stops, cx=0.5, cy=0.5, r=0.5, fx=None, fy=None, units="objectBoundingBox"):
    s = "".join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"/>' for o, c, a in stops)
    f = f' fx="{fx}" fy="{fy}"' if fx is not None else ""
    defs.append(f'<radialGradient id="{id}" gradientUnits="{units}" cx="{cx}" cy="{cy}" r="{r}"{f}>{s}</radialGradient>')


# Grain: the risograph speckle of the reference, laid over a shape in its own colours (lighter and darker specks).
defs.append(
    '<filter id="grain" x="0" y="0" width="1" height="1" color-interpolation-filters="sRGB">'
    '<feTurbulence type="fractalNoise" baseFrequency="1.4" numOctaves="1" seed="3" result="n"/>'
    '<feColorMatrix in="n" type="matrix" values="0 0 0 0 1  0 0 0 0 0.98  0 0 0 0 0.7  0 0 0 -3.2 1.62" result="lite"/>'
    '<feComposite in="lite" in2="SourceGraphic" operator="in" result="lite1"/><feComponentTransfer in="lite1" result="lite2"><feFuncA type="linear" slope="0.38"/></feComponentTransfer>'
    '<feMerge><feMergeNode in="SourceGraphic"/><feMergeNode in="lite2"/></feMerge></filter>'
)
defs.append(
    '<filter id="grainDark" x="0" y="0" width="1" height="1" color-interpolation-filters="sRGB">'
    '<feTurbulence type="fractalNoise" baseFrequency="1.1" numOctaves="2" seed="9" result="n"/>'
    '<feColorMatrix in="n" type="matrix" values="0 0 0 0 0.02  0 0 0 0 0.18  0 0 0 0 0.08  0 0 0 -2.6 1.3" result="d"/>'
    '<feComposite in="d" in2="SourceGraphic" operator="in" result="d2"/>'
    '<feMerge><feMergeNode in="SourceGraphic"/><feMergeNode in="d2"/></feMerge></filter>'
)

# ── Sky ──────────────────────────────────────────────────────────────────────────────────────────────────────
lin("sky", [(0, "#2b8fd0", 1), (0.55, "#58b2e2", 1), (1, "#a9dcf2", 1)])
add(f'<rect width="{W}" height="420" fill="url(#sky)"/>')
# Wind: wide pale bands sweeping down to the left, soft on their upper edge.
lin("wind", [(0, "#ffffff", 0), (0.45, "#ffffff", 0.85), (1, "#ffffff", 0.05)], 0, 0, 0, 1)
lin("windR", [(0, "#ffffff", 0.0), (0.5, "#f2fbff", 0.75), (1, "#ffffff", 0)], 0, 0, 1, 0)
bands = [
    [(-80, 40), (300, 60), (720, 150), (1040, 250), (1240, 330), (1150, 350), (860, 300), (480, 190), (120, 120), (-80, 110)],
    [(-60, 210), (200, 200), (520, 250), (760, 330), (640, 345), (320, 300), (40, 270), (-60, 270)],
    [(700, 105), (1100, 95), (1450, 120), (1700, 150), (1700, 175), (1400, 160), (1050, 140), (760, 130)],
    [(1180, 230), (1420, 215), (1700, 230), (1700, 252), (1440, 246), (1220, 250)],
]
for i, b in enumerate(bands):
    add(f'<path d="{smooth(b)}" fill="url(#wind)" opacity="{0.9 - 0.12 * i}"/>')
# Thin streaks of high wind.
for (x1, y1, x2, y2, a) in [(380, 112, 1260, 146, 0.75), (600, 146, 1420, 182, 0.45), (1120, 168, 1600, 140, 0.7), (980, 184, 1400, 176, 0.45)]:
    mx, my = (x1 + x2) / 2, min(y1, y2) - 18
    add(f'<path d="M{x1},{y1} Q{mx},{my} {x2},{y2}" fill="none" stroke="#ffffff" stroke-width="3" stroke-linecap="round" opacity="{a}"/>')

# ── Far land: a hazy ridge, a village's roofs ─────────────────────────────────────────────────────────────────
add(f'<path d="{smooth([(-20, 372), (200, 352), (420, 360), (700, 340), (980, 352), (1240, 334), (1460, 344), (1620, 336), (1620, 460), (-20, 460)])}" fill="#7fb7a6"/>')
for x, w_, h_ in [(1230, 26, 16), (1262, 18, 22), (1286, 30, 14), (1322, 16, 18), (1346, 24, 12)]:
    add(f'<rect x="{x}" y="{338 - h_}" width="{w_}" height="{h_ + 8}" fill="#8cc0c4"/>')

# ── Fields, far to near ────────────────────────────────────────────────────────────────────────────────────────
fields = [
    ("#3c9a3c", [(-20, 400), (180, 370), (420, 382), (650, 362), (880, 374), (1120, 356), (1380, 368), (1620, 352), (1620, 520), (-20, 520)]),
    ("#1f7a2e", [(-20, 430), (240, 408), (520, 430), (760, 412), (980, 428), (1240, 402), (1620, 418), (1620, 560), (-20, 560)]),
    ("#53b13b", [(300, 520), (560, 455), (800, 440), (1060, 452), (1280, 430), (1620, 440), (1620, 640), (300, 640)]),
    ("#2c8a32", [(820, 600), (1000, 520), (1240, 498), (1460, 488), (1620, 496), (1620, 700), (820, 700)]),
    ("#6cc041", [(-20, 520), (160, 470), (380, 480), (560, 540), (700, 640), (760, 760), (-20, 760)]),
    ("#4aa83a", [(520, 1000), (600, 760), (760, 640), (1000, 600), (1300, 580), (1620, 600), (1620, 1000)]),
    ("#7cc845", [(-20, 700), (240, 640), (460, 650), (640, 730), (720, 860), (700, 1000), (-20, 1000)]),
]
def shade(hexc, f):
    r, g, b = (int(hexc[i:i + 2], 16) for i in (1, 3, 5))
    m = (lambda v: min(255, int(v + (255 - v) * f))) if f > 0 else (lambda v: int(v * (1 + f)))
    return f"#{m(r):02x}{m(g):02x}{m(b):02x}"


for i, (col, pts) in enumerate(fields):
    lin(f"f{i}", [(0, shade(col, 0.22), 1), (0.35, col, 1), (1, shade(col, -0.22), 1)])
    add(f'<path d="{smooth(pts)}" fill="url(#f{i})"/>')
    # The crest's own lit rim.
    top = sorted(pts, key=lambda q: q[1])[0][1]
    rim = [(x, y) for x, y in pts if y < top + 60 and 0 <= x <= W]
    if len(rim) >= 3:
        add(f'<path d="{smooth(rim, False)}" fill="none" stroke="{shade(col, 0.35)}" stroke-width="3" opacity="0.5"/>')
# Patchwork: darker and lighter fields laid in strips across the slopes.
patches = [
    ("#17692a", 0.75, [(560, 470), (760, 446), (900, 470), (720, 520)]),
    ("#8fd34e", 0.55, [(900, 470), (1080, 455), (1200, 480), (1020, 510)]),
    ("#185f27", 0.8, [(1000, 540), (1240, 512), (1440, 520), (1300, 590), (1080, 600)]),
    ("#9ad653", 0.5, [(1300, 590), (1440, 520), (1620, 515), (1620, 600)]),
    ("#2f9434", 0.7, [(120, 520), (300, 495), (420, 520), (260, 560)]),
    ("#a6db5a", 0.45, [(360, 600), (520, 570), (620, 640), (460, 680)]),
    ("#1d7430", 0.6, [(780, 700), (980, 640), (1160, 650), (1000, 740), (820, 760)]),
]
for col, a, pts in patches:
    add(f'<path d="{smooth(pts)}" fill="{col}" opacity="{a}"/>')

# ── Light shafts across the land (clipped to it) ───────────────────────────────────────────────────────────────
defs.append(f'<clipPath id="land"><rect x="0" y="330" width="{W}" height="{H - 330}"/></clipPath>')
lin("shaft", [(0, "#fbffc8", 0), (0.5, "#fbffc8", 0.22), (1, "#fbffc8", 0)], 0, 0, 1, 0)
add('<g clip-path="url(#land)">')
for (x, wdt) in [(1120, 260), (1480, 150)]:
    add(f'<path d="M{x},330 L{x + wdt},330 L{x + wdt - 620},1000 L{x - 620},1000 Z" fill="url(#shaft)"/>')
add("</g>")

# ── The stream ─────────────────────────────────────────────────────────────────────────────────────────────────
stream = [(560, 470), (520, 520), (600, 560), (560, 610), (430, 650), (380, 700), (460, 760), (360, 810), (160, 850), (-30, 900)]
add(f'<path d="{smooth(stream, False)}" fill="none" stroke="#1f84cf" stroke-width="7" stroke-linecap="round"/>')
add(f'<path d="{smooth(stream, False)}" fill="none" stroke="#7fd0f5" stroke-width="2.5" stroke-linecap="round" transform="translate(-1,-2)"/>')


# ── Trees: crowns of overlapping balls, dark below and lit above-right, with grain ───────────────────────────────
TREE_N = [0]


def tree(cx, cy, r, trunk=True, dark="#165e2a", mid="#2f8f36", lit="#9fd24a", hi="#dff07a"):
    TREE_N[0] += 1
    gid = f"t{TREE_N[0]}"
    rad(gid, [(0, hi, 1), (0.25, lit, 1), (0.6, mid, 1), (1, dark, 1)], cx=cx + 0.35 * r, cy=cy - 0.55 * r, r=1.75 * r, fx=cx + 0.45 * r, fy=cy - 0.7 * r, units="userSpaceOnUse")
    g = []
    if trunk:
        g.append(f'<ellipse cx="{cx}" cy="{cy + r * 1.37}" rx="{r * 0.85}" ry="{r * 0.13}" fill="#0f4f22" opacity="0.3"/>')
        g.append(f'<path d="M{cx - r * 0.06},{cy + r * 0.2} Q{cx - r * 0.1},{cy + r * 0.9} {cx - r * 0.16},{cy + r * 1.36} L{cx + r * 0.12},{cy + r * 1.36} Q{cx + r * 0.06},{cy + r * 0.9} {cx + r * 0.07},{cy + r * 0.2} Z" fill="#4e321e"/>')
    balls = [(-0.5, 0.2, 0.6), (0.45, 0.16, 0.64), (0.0, -0.22, 0.8), (-0.2, 0.42, 0.58), (0.32, 0.45, 0.55), (-0.62, -0.15, 0.42)]
    # One crown shape filled by one light: the balls together, then a few darker lumps underneath.
    crown = "".join(f'<circle cx="{cx + bx * r:.1f}" cy="{cy + by * r:.1f}" r="{br * r:.1f}"/>' for bx, by, br in balls)
    g.append(f'<g fill="url(#{gid})">{crown}</g>')
    for bx, by, br in balls[3:5]:
        g.append(f'<path d="M{cx + (bx - br * 0.9) * r:.1f},{cy + (by + 0.1) * r:.1f} a{br * 0.9 * r:.1f},{br * 0.62 * r:.1f} 0 0 0 {br * 1.8 * r:.1f},0 Z" fill="{dark}" opacity="0.45"/>')
    add(f'<g filter="url(#grain)">{"".join(g)}</g>')


# Bushes behind the cottage, a lone tree mid-field, the big trees on the left.
for x, y, r in [(1180, 352, 38), (1236, 360, 30), (1400, 350, 44), (1470, 362, 34), (1560, 344, 52), (40, 360, 50), (110, 372, 40)]:
    tree(x, y, r, trunk=False, dark="#1c6a2c", mid="#3a9a3a", lit="#b5dc55", hi="#eaf38a")
# The cottage.
add('<g><rect x="1300" y="334" width="66" height="34" fill="#f3d9a6"/><rect x="1300" y="334" width="66" height="8" fill="#d9b98a"/>'
    '<path d="M1292,338 L1312,312 L1374,312 L1372,338 Z" fill="#e0552f"/><path d="M1292,338 L1312,312 L1318,312 L1300,338 Z" fill="#b63e22"/>'
    '<rect x="1316" y="346" width="10" height="12" fill="#5a3a26"/><rect x="1340" y="344" width="14" height="10" fill="#7fb2c6"/></g>')
tree(905, 470, 30, dark="#1d6c33", mid="#38a0a0", lit="#9fe0c8", hi="#e6fff2")
tree(150, 520, 170)
tree(-30, 420, 150, dark="#124f23", mid="#24792f", lit="#80c247", hi="#d0ec70")
tree(290, 500, 95, dark="#17652b", mid="#3a9a3a", lit="#b5dc55", hi="#f0f59a")

# ── Sheep grazing ─────────────────────────────────────────────────────────────────────────────────────────────
for x, y, s, f in [(540, 640, 1, 1), (360, 735, 1.1, -1), (400, 722, 1, 1), (300, 790, 1.2, 1), (600, 690, 0.9, -1), (520, 800, 1.1, 1)]:
    add(f'<g transform="translate({x},{y}) scale({s * f},{s})"><ellipse cx="0" cy="0" rx="13" ry="8" fill="#f6efd8"/>'
        f'<ellipse cx="0" cy="-2" rx="11" ry="5" fill="#fffaf0"/><ellipse cx="12" cy="-1" rx="4.5" ry="4" fill="#3b3128"/>'
        f'<ellipse cx="0" cy="9" rx="12" ry="2.4" fill="#1a6a2a" opacity="0.35"/></g>')

# ── Wild grass and flowers, bottom right ───────────────────────────────────────────────────────────────────────
tufts = [("#f2a531", "#d9761f"), ("#f7cf4b", "#e0a52a"), ("#b9c94a", "#7ea63a"), ("#e8842c", "#c45a1c"), ("#5f9e3a", "#2f6c2a")]
add(f'<path d="{smooth([(840, 1010), (980, 940), (1150, 905), (1330, 880), (1500, 850), (1640, 830), (1640, 1010)])}" fill="#2a5a22"/>')
blades = []
for k in range(34):
    bx = 900 + k / 33 * 720 + rnd.uniform(-20, 20)
    t = (bx - 900) / 720
    light, deep = tufts[rnd.randrange(len(tufts))]
    for j in range(rnd.randint(5, 9)):
        x = bx + rnd.uniform(-26, 26)
        ln = (150 + rnd.random() * 280) * (0.45 + 0.75 * t)
        lean = rnd.uniform(-70, 40) + (j - 4) * 9
        w0 = rnd.uniform(5, 12)
        tipx, tipy = x + lean, 1004 - ln
        c1 = (x + lean * 0.1, 1004 - ln * 0.45)
        lin(f"b{k}_{j}", [(0, light, 1), (1, deep, 1)])
        blades.append((ln, f'<path d="M{x - w0:.1f},1004 Q{c1[0] - w0 * 0.5:.1f},{c1[1]:.1f} {tipx:.1f},{tipy:.1f} Q{c1[0] + w0 * 0.5:.1f},{c1[1]:.1f} {x + w0:.1f},1004 Z" fill="url(#b{k}_{j})"/>'))
add('<g>' + "".join(b for _, b in sorted(blades, key=lambda b: -b[0])) + "</g>")
# Tall stems with flowers: cornflowers, poppies, daisies.
for i in range(16):
    x = 1000 + rnd.random() * 600
    top = 600 + rnd.random() * 260
    lean = (rnd.random() - 0.5) * 60
    add(f'<path d="M{x:.1f},1000 Q{x + lean * 0.3:.1f},{(top + 1000) / 2:.1f} {x + lean:.1f},{top:.1f}" fill="none" stroke="#4f8f34" stroke-width="2.5"/>')
    kind = i % 3
    fx, fy = x + lean, top
    if kind == 0:  # cornflower
        for a in range(9):
            ang = a / 9 * math.tau
            add(f'<path d="M{fx:.1f},{fy:.1f} L{fx + math.cos(ang - 0.25) * 15:.1f},{fy + math.sin(ang - 0.25) * 11:.1f} L{fx + math.cos(ang + 0.25) * 15:.1f},{fy + math.sin(ang + 0.25) * 11:.1f} Z" fill="#3f6fd6"/>')
        add(f'<circle cx="{fx:.1f}" cy="{fy:.1f}" r="4" fill="#24357a"/>')
    elif kind == 1:  # poppy
        add(f'<circle cx="{fx - 5:.1f}" cy="{fy:.1f}" r="9" fill="#e2401f"/><circle cx="{fx + 5:.1f}" cy="{fy:.1f}" r="9" fill="#f05a2a"/><circle cx="{fx:.1f}" cy="{fy - 4:.1f}" r="8" fill="#f46a33"/><circle cx="{fx:.1f}" cy="{fy:.1f}" r="3" fill="#3a1a10"/>')
    else:  # daisy
        for a in range(10):
            ang = a / 10 * math.tau
            add(f'<ellipse cx="{fx + math.cos(ang) * 8:.1f}" cy="{fy + math.sin(ang) * 6:.1f}" rx="6" ry="2.6" transform="rotate({math.degrees(ang):.0f} {fx + math.cos(ang) * 8:.1f} {fy + math.sin(ang) * 6:.1f})" fill="#ffffff"/>')
        add(f'<circle cx="{fx:.1f}" cy="{fy:.1f}" r="4" fill="#f5c22c"/>')
# A few blades in the near left corner too.
for i in range(40):
    x = rnd.random() * 380
    ln = 50 + rnd.random() * 120
    lean = (rnd.random() - 0.5) * 50
    add(f'<path d="M{x - 4:.1f},1002 Q{x + lean * 0.3:.1f},{1000 - ln / 2:.1f} {x + lean:.1f},{1000 - ln:.1f} Q{x + lean * 0.3 + 2:.1f},{1000 - ln / 2:.1f} {x + 4:.1f},1002 Z" fill="{rnd.choice(["#3f8a2f", "#5aa83a", "#2c6e28"])}"/>')

svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">'
       f'<defs>{"".join(defs)}</defs>{"".join(out)}</svg>')
open(sys.argv[1] if len(sys.argv) > 1 else "scene-meadow.svg", "w", encoding="utf-8").write(svg)
