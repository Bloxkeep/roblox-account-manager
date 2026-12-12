# Spring (theme "spring"): a tulip field under a periwinkle sky, after the layout of Dribbble shot 26689274
# "Stylized Wide Tulip Field Landscape" by Xinyan (cloud banks and dark woods framing both sides, the field's edge
# bowing up at the sides, tulips in rows from small and far to large and near, dark bushes in the bottom corners).
# Writes scene-spring.svg (1600 x 1000).
import math, random, sys

sys.path.insert(0, __import__("os").path.dirname(__file__))
from kit import Svg, smooth  # noqa: E402

W, H = 1600, 1000
rnd = random.Random(11)
s = Svg(W, H)

# ── Sky ──
s.lin("sky", [(0, "#6379df", 1), (0.6, "#8b9cee", 1), (1, "#b3bff6", 1)])
s.add(f'<rect width="{W}" height="560" fill="url(#sky)"/>')
for (x1, y1, x2, y2, a) in [(380, 150, 900, 170, 0.35), (980, 120, 1420, 110, 0.3), (560, 300, 1060, 330, 0.25), (1100, 250, 1500, 262, 0.3)]:
    s.add(f'<path d="M{x1},{y1} Q{(x1 + x2) / 2},{min(y1, y2) - 10} {x2},{y2}" fill="none" stroke="#dfe5ff" stroke-width="9" stroke-linecap="round" opacity="{a}"/>')


def bank(pts, col, a=1):
    s.add(f'<path d="{smooth(pts)}" fill="{col}" opacity="{a}"/>')


# Cloud banks rising at both sides: heaps of round puffs, three tones, the lightest on top.
def puffs(x0, x1, base, peak, side, col, seed, a=1):
    r = random.Random(seed)
    out = []
    x = x0
    while x < x1:
        t = (x - x0) / (x1 - x0)
        hgt = peak * (1 - t) if side < 0 else peak * t
        rr = r.uniform(40, 80) + hgt * 0.25
        out.append(f'<circle cx="{x:.0f}" cy="{base + 10:.0f}" r="{rr * 0.9:.0f}"/>')
        out.append(f'<circle cx="{x:.0f}" cy="{base - hgt + rr * 0.35:.0f}" r="{rr:.0f}"/>')
        x += rr * 0.9
    s.add(f'<g fill="{col}" opacity="{a}">{"".join(out)}</g>')


puffs(-80, 640, 470, 300, -1, "#a1aef2", 1)
puffs(-60, 520, 460, 250, -1, "#bcc6f8", 2)
puffs(-60, 380, 430, 190, -1, "#dbe1fd", 3, 0.7)
puffs(960, 1700, 470, 320, 1, "#a1aef2", 4)
puffs(1080, 1700, 460, 270, 1, "#bcc6f8", 5)
puffs(1220, 1700, 430, 210, 1, "#dbe1fd", 6, 0.7)


# Dark woods behind the field's edge: rounded crowns side by side.
def woods(x0, x1, base, top, col, seed):
    r = random.Random(seed)
    out = []
    x = x0
    while x < x1:
        t = (x - x0) / (x1 - x0)
        hh = top * (0.45 + 0.55 * r.random())
        rr = r.uniform(18, 34)
        out.append(f'<ellipse cx="{x:.0f}" cy="{base - hh + rr:.0f}" rx="{rr:.0f}" ry="{rr * 1.35:.0f}"/><rect x="{x - rr:.0f}" y="{base - hh + rr:.0f}" width="{rr * 2:.0f}" height="{hh + 20:.0f}"/>')
        x += rr * 1.3
    s.add(f'<g fill="{col}">{"".join(out)}</g>')


woods(-40, 470, 480, 130, "#4a55bd", 3)
woods(-40, 330, 486, 90, "#353f9e", 4)
woods(1120, 1640, 480, 140, "#4a55bd", 5)
woods(1300, 1640, 488, 100, "#353f9e", 6)
woods(470, 1130, 486, 22, "#6070cc", 7)

# ── The field: its edge bowing up at the sides ──
s.lin("field", [(0, "#8adcc0", 1), (0.12, "#5cc3a2", 1), (0.5, "#3aa48a", 1), (1, "#25806e", 1)])
edge = lambda x: 452 + 34 * (1 - ((x - 800) / 800) ** 2)  # noqa: E731
s.add(f'<path d="M-10,1010 L-10,{edge(-10):.1f} ' + " ".join(f"L{x},{edge(x):.1f}" for x in range(0, 1601, 40)) + ' L1610,1010 Z" fill="url(#field)"/>')
s.add(f'<path d="M-10,{edge(-10) + 3:.1f} ' + " ".join(f"L{x},{edge(x) + 3:.1f}" for x in range(0, 1601, 40)) + '" fill="none" stroke="#b9f0dc" stroke-width="4" opacity="0.7"/>')
# Soft swells across the field, a shade lighter.
for y, a in [(600, 0.18), (720, 0.14), (860, 0.12)]:
    s.add(f'<path d="M-10,{y + 40} Q400,{y - 30} 800,{y + 10} T1610,{y - 10} L1610,{y + 120} L-10,{y + 140} Z" fill="#9de6c9" opacity="{a}"/>')
# Specks.
for i in range(420):
    x, y = rnd.uniform(0, W), rnd.uniform(500, 1000)
    s.add(f'<circle cx="{x:.0f}" cy="{y:.0f}" r="{1 + (y - 500) / 160:.1f}" fill="#1f7565" opacity="0.35"/>')

# ── Tulips ──
COLS = [("#c7f2e3", "#9fdcc8"), ("#e6e65a", "#c9c43a"), ("#ef4d3f", "#c9332a"), ("#a9b84f", "#8a9a3c"), ("#f58fb0", "#e0668f"), ("#c7f2e3", "#9fdcc8"), ("#e6e65a", "#c9c43a")]


def tulip(x, y, sz, col, dark, leaves):
    # Stem from the flower down past the bottom of its row.
    stem = sz * 3.2
    s.add(f'<path d="M{x:.1f},{y:.1f} L{x:.1f},{y + stem:.1f}" stroke="#1f7a5c" stroke-width="{max(1.2, sz * 0.12):.1f}"/>')
    if leaves:
        s.add(f'<path d="M{x:.1f},{y + stem:.1f} Q{x - sz * 1.1:.1f},{y + stem * 0.55:.1f} {x - sz * 0.9:.1f},{y + stem * 0.2:.1f} Q{x - sz * 0.35:.1f},{y + stem * 0.6:.1f} {x:.1f},{y + stem:.1f} Z" fill="#1f7a5c"/>')
        s.add(f'<path d="M{x:.1f},{y + stem:.1f} Q{x + sz * 1.0:.1f},{y + stem * 0.6:.1f} {x + sz * 0.8:.1f},{y + stem * 0.32:.1f} Q{x + sz * 0.3:.1f},{y + stem * 0.65:.1f} {x:.1f},{y + stem:.1f} Z" fill="#26896a"/>')
    w_, h_ = sz * 0.62, sz
    cup = (f"M{x - w_:.1f},{y - h_ * 0.55:.1f} Q{x - w_ * 1.05:.1f},{y + h_ * 0.35:.1f} {x:.1f},{y + h_ * 0.42:.1f} "
           f"Q{x + w_ * 1.05:.1f},{y + h_ * 0.35:.1f} {x + w_:.1f},{y - h_ * 0.55:.1f} "
           f"L{x + w_ * 0.5:.1f},{y - h_ * 0.2:.1f} L{x:.1f},{y - h_ * 0.62:.1f} L{x - w_ * 0.5:.1f},{y - h_ * 0.2:.1f} Z")
    s.add(f'<path d="{cup}" fill="{col}"/>')
    # The middle petal in front, a shade darker at its edge.
    s.add(f'<path d="M{x - w_ * 0.5:.1f},{y - h_ * 0.2:.1f} Q{x:.1f},{y - h_ * 0.72:.1f} {x + w_ * 0.5:.1f},{y - h_ * 0.2:.1f} Q{x + w_ * 0.55:.1f},{y + h_ * 0.3:.1f} {x:.1f},{y + h_ * 0.42:.1f} Q{x - w_ * 0.55:.1f},{y + h_ * 0.3:.1f} {x - w_ * 0.5:.1f},{y - h_ * 0.2:.1f} Z" fill="{dark}" opacity="0.35"/>')
    s.add(f'<path d="M{x - w_ * 0.25:.1f},{y - h_ * 0.25:.1f} Q{x - w_ * 0.35:.1f},{y + h_ * 0.1:.1f} {x - w_ * 0.1:.1f},{y + h_ * 0.3:.1f}" fill="none" stroke="#ffffff" stroke-width="{max(1, sz * 0.06):.1f}" opacity="0.45" stroke-linecap="round"/>')


rows = []
y = 470
while y < 1060:
    d = (y - 455) / 545
    sz = 5 + 92 * d ** 1.9
    gap = sz * 2.9 + 10
    x = rnd.uniform(-gap, 0)
    row = []
    while x < W + gap:
        if not (rnd.random() < 0.22):
            row.append((x + rnd.uniform(-gap * 0.2, gap * 0.2), y + rnd.uniform(-3, 3) * (1 + d * 4), sz * rnd.uniform(0.85, 1.15)))
        x += gap * rnd.uniform(0.85, 1.2)
    rows.append((d, row))
    y += max(11, sz * 1.25)
for d, row in rows:
    for x, yy, sz in row:
        if yy < edge(x) + 4:
            continue
        col, dark = rnd.choice(COLS)
        tulip(x, yy, sz, col, dark, sz > 26)

# ── Dark bushes in the bottom corners ──
for cx, cy, r, flip in [(60, 980, 190, 1), (1560, 990, 170, -1)]:
    blobs = [(-0.5, 0.1, 0.65), (0, -0.25, 0.8), (0.55, 0.05, 0.62), (0.2, 0.3, 0.6), (-0.3, 0.35, 0.55)]
    s.add('<g>' + "".join(f'<circle cx="{cx + bx * r * flip:.0f}" cy="{cy + by * r:.0f}" r="{br * r:.0f}" fill="#1f2a78"/>' for bx, by, br in blobs) + '</g>')
    for i in range(5):
        a0 = -math.pi / 2 + (i - 2) * 0.42
        x1, y1 = cx, cy + r * 0.4
        x2, y2 = cx + math.cos(a0) * r * 0.9 * flip, cy + math.sin(a0) * r * 0.9
        s.add(f'<path d="M{x1:.0f},{y1:.0f} Q{(x1 + x2) / 2 + 20 * flip:.0f},{(y1 + y2) / 2:.0f} {x2:.0f},{y2:.0f}" fill="none" stroke="#3a4bb0" stroke-width="5" stroke-linecap="round"/>')

s.save(sys.argv[1] if len(sys.argv) > 1 else "scene-spring.svg")
