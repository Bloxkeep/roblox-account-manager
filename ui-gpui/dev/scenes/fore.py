# Each picture's own foreground. The pictures all came with the same thing in front: clumps of grass, reeds or
# flowers along the bottom edge, so every theme looked like the last one. This takes those clumps out and puts in
# front what belongs to that place (a fence and hydrangeas at Da Lat, a junk at Ha Long, paper lanterns on the Hoai
# river, gravestones for Halloween, a tent under the aurora…), drawn the way the pictures are drawn: flat shapes, a
# side toward the light and a side away from it, a shadow where a thing meets the ground, a reflection where it
# stands in still water.
#
#   python dev/scenes/fore_scenes.py NAME SCENE.svg      (the pieces are here, each picture's own in fore_scenes.py)
import math
import random
import re
import sys

# ---------------------------------------------------------------------------------------------------------------
# Taking the old clumps out.

GROUP = re.compile(r'<g transform="translate\(([-\d.]+),([-\d.]+)\)(?: scale\([-\d.]+,[-\d.]+\))?"[^>]*>')
STEM = re.compile(r'<path d="M ?-?[\d.]+,-?[\d.]+ [QLC]')


def _group_end(s, at):
    depth = 0
    for m in re.compile(r"<(/?)g\b[^>]*?(/?)>").finditer(s, at):
        if m.group(1):
            depth -= 1
        elif not m.group(2):
            depth += 1
        if depth == 0:
            return m.end()
    return len(s)


def clear(s, below, keep=()):
    """Takes out every plant clump (a placed group of eight or more blades, stems or fronds) whose foot is below
    `below`, except those at the (x, y) feet in `keep`."""
    cut = []
    for m in GROUP.finditer(s):
        x, y = float(m.group(1)), float(m.group(2))
        if y < below or any(abs(x - kx) < 2 and abs(y - ky) < 2 for kx, ky in keep):
            continue
        end = _group_end(s, m.start())
        if len(STEM.findall(s, m.end(), end)) >= 8:
            cut.append((m.start(), end))
    for a, b in sorted(cut, reverse=True):
        s = s[:a] + s[b:]
    return s, len(cut)


STROKE = re.compile(r'<path d="M ?(-?[\d.]+),(-?[\d.]+)((?: [LQ]? ?-?[\d.]+,-?[\d.]+){1,3})"[^>]*fill="none"[^>]*/>')
HEAD = re.compile(r'<(?:ellipse|circle) [^>]*?c?x="(-?[\d.]+)" c?y="(-?[\d.]+)"[^>]*/>')


def clear_stalks(s, below):
    """Takes out loose stalks (a stroked, mostly upright line of two to four points whose foot is below `below`) and
    the small seed heads at their tips; the grass drawn line by line rather than as clumps."""
    cut, tips = [], []
    for m in STROKE.finditer(s):
        x0, y0 = float(m.group(1)), float(m.group(2))
        pts = [(float(a), float(b)) for a, b in re.findall(r"(-?[\d.]+),(-?[\d.]+)", m.group(3))]
        x1, y1 = pts[-1]
        if y0 < below or abs(y1 - y0) < 12 or abs(y1 - y0) < abs(x1 - x0):
            continue
        cut.append((m.start(), m.end()))
        tips.append((x1, y1))
    for m in HEAD.finditer(s):
        x, y = float(m.group(1)), float(m.group(2))
        if any(abs(x - tx) < 9 and abs(y - ty) < 14 for tx, ty in tips):
            cut.append((m.start(), m.end()))
    for a, b in sorted(set(cut), reverse=True):
        s = s[:a] + s[b:]
    return s, len(tips)


CLOSED = re.compile(r'<path d="M(-?[\d.]+,-?[\d.]+(?: L-?[\d.]+,-?[\d.]+){2,8}) Z" fill="(#[0-9a-fA-F]{6})"[^>]*/>')
BARB = re.compile(r'<path d="M(-?[\d.]+),(-?[\d.]+) L(-?[\d.]+),(-?[\d.]+)" fill="none"[^>]*/>')


def clear_shapes(s, test):
    """Takes out every closed polygon (M … L … Z, filled) whose points pass `test(points)`."""
    cut = []
    for m in re.finditer(r'<path d="M(-?[\d.]+,-?[\d.]+(?: L-?[\d.]+,-?[\d.]+)+) Z"[^>]*/>', s):
        pts = [tuple(map(float, p.split(","))) for p in re.findall(r"-?[\d.]+,-?[\d.]+", m.group(1))]
        if test(pts):
            cut.append((m.start(), m.end()))
    for a, b in sorted(cut, reverse=True):
        s = s[:a] + s[b:]
    return s, len(cut)


def clear_blades(s, below, fills):
    """Takes out grass drawn blade by blade: small closed shapes in one of the ground's `fills` (a blade: 4–5
    points, much taller than wide; a seed head: 6–9 points, small) whose foot is below `below`; and the short barbs
    of the stalks taken out by clear_stalks."""
    cut = []
    fills = {f.lower() for f in fills}
    for m in CLOSED.finditer(s):
        if m.group(2).lower() not in fills:
            continue
        pts = [tuple(map(float, p.split(","))) for p in re.findall(r"-?[\d.]+,-?[\d.]+", m.group(1))]
        xs, ys = [p[0] for p in pts], [p[1] for p in pts]
        w, h = max(xs) - min(xs), max(ys) - min(ys)
        if max(ys) < below:
            continue
        if (len(pts) in (4, 5) and h > 14 and h > 1.6 * w) or (6 <= len(pts) <= 9 and w < 14 and h < 14):
            cut.append((m.start(), m.end()))
    for m in BARB.finditer(s):
        x0, y0, x1, y1 = (float(m.group(k)) for k in (1, 2, 3, 4))
        if min(y0, y1) > below and math.hypot(x1 - x0, y1 - y0) < 16 and abs(y1 - y0) > 0.3 * math.hypot(x1 - x0, y1 - y0):
            cut.append((m.start(), m.end()))
    for a, b in sorted(cut, reverse=True):
        s = s[:a] + s[b:]
    return s, len(cut)


def clear_thin(s, below, xs=None, wide=16.0, tall=320.0, slim=40.0):
    """Takes out whatever is thin and low: every path (outside defs) whose box ends below `below`, starts no more
    than `tall` above it, and is narrow (at most `wide` across, or much taller than wide): the blades, stalks, seed
    barbs and reed stems of grass drawn piece by piece in any style. `xs`: only boxes inside these (x0, x1) spans."""
    cut = []
    defs = [(m.start(), m.end()) for m in re.finditer(r"<(defs|clipPath|mask)\b.*?</\1>", s, re.S)]
    for m in re.finditer(r'<path d="([^"]*)"[^>]*/>', s):
        if any(a <= m.start() < b for a, b in defs) or re.search(r"[a-z]", m.group(1).replace("e", "")):
            continue
        nums = [float(v) for v in re.findall(r"-?\d+\.?\d*", m.group(1))]
        if len(nums) < 4:
            continue
        px, py = nums[0::2], nums[1::2]
        w, h = max(px) - min(px), max(py) - min(py)
        if max(py) < below or min(py) < below - tall:
            continue
        if xs and not any(x0 <= min(px) and max(px) <= x1 for x0, x1 in xs):
            continue
        if w <= wide or (h >= 2.2 * w and w <= slim):
            cut.append((m.start(), m.end()))
    for a, b in sorted(cut, reverse=True):
        s = s[:a] + s[b:]
    return s, len(cut)


# ---------------------------------------------------------------------------------------------------------------
# Drawing helpers.

def _mix(a, b, t):
    a, b = a.lstrip("#"), b.lstrip("#")
    return "#" + "".join(f"{round(int(a[i:i + 2], 16) * (1 - t) + int(b[i:i + 2], 16) * t):02x}" for i in (0, 2, 4))


def _poly(pts, fill, extra=""):
    return f'<path d="M{" L".join(f"{x:.1f},{y:.1f}" for x, y in pts)} Z" fill="{fill}"{extra}/>'


def _mirror(svg, axis, opacity, squash=0.8):
    """The same shapes upside down about the waterline y = axis, a little flattened, faint: a reflection."""
    return (f'<g transform="translate(0,{axis * (1 + squash):.1f}) scale(1,{-squash})" opacity="{opacity}">'
            f"{svg}</g>")


def shadow(x, y, w, h, colour, alpha):
    return f'<ellipse cx="{x:.1f}" cy="{y:.1f}" rx="{w:.1f}" ry="{h:.1f}" fill="{colour}" fill-opacity="{alpha}"/>'


# ---------------------------------------------------------------------------------------------------------------
# Things.

def rock(rng, x, base, w, h, lit, dark, sun_x, snow=None, cap=0.0):
    """A boulder: an uneven top over a wide foot, its face toward the light lit, a second facet between, the rest in
    shade. `snow`: a cap of that colour lying on its top (`cap` of its height)."""
    n = 7
    top = []
    for i in range(n + 1):
        t = i / n
        a = math.pi * (1 - t)
        r = 1 + rng.uniform(-0.12, 0.12)
        top.append((x + math.cos(a) * w / 2 * r, base - math.sin(a) ** 0.75 * h * r))
    top[0] = (x - w / 2, base)
    top[-1] = (x + w / 2, base)
    out = [_poly(top, dark)]
    toward = 1 if sun_x > x else -1
    # The lit face: from the crest down the sun's side.
    crest = min(range(1, n), key=lambda i: top[i][1])
    ridge_foot = (x + toward * w * rng.uniform(0.02, 0.14), base)
    if toward > 0:
        face = [ridge_foot] + [top[crest]] + top[crest + 1:]
    else:
        face = top[:crest + 1] + [ridge_foot]
    out.append(_poly(face, lit))
    mid = _mix(lit, dark, 0.5)
    k = crest - toward if 0 < crest - toward < n else crest
    out.append(_poly([top[crest], top[k], (top[k][0] * 0.5 + ridge_foot[0] * 0.5, base - h * 0.25), ridge_foot], mid,
                     ' fill-opacity="0.55"'))
    if snow:
        cut = base - h * (1 - cap)
        cap_pts = [(px, py) for px, py in top if py <= cut]
        if len(cap_pts) >= 2:
            l, r = cap_pts[0], cap_pts[-1]
            drip = [(r[0] - (r[0] - l[0]) * t, cut + rng.uniform(-2, 4) * (1 if 0 < t < 1 else 0))
                    for t in (0, 0.25, 0.5, 0.75, 1)]
            out.append(_poly(cap_pts + drip, snow))
    return "".join(out)


def rocks(rng, spots, lit, dark, sun_x, ground, alpha=0.35, water=None, snow=None):
    """Several boulders, each (x, foot, width, height), with a contact shadow on the side away from the light; in
    water (`water` = waterline y, reflection opacity), mirrored below."""
    out = []
    for x, base, w, h in spots:
        away = -1 if sun_x > x else 1
        body = rock(rng, x, base, w, h, lit, dark, sun_x, snow, 0.35)
        if water:
            out.append(_mirror(body, base, water))
        else:
            out.append(shadow(x + away * w * 0.15, base, w * 0.62, max(3, h * 0.08), ground, alpha))
        out.append(body)
    return "".join(out)


def fence(rng, feet, post_h, wood, lit, sun_x, rails=(0.38, 0.78), width=7.0):
    """A rustic fence: posts at `feet` (x, y), each `post_h` × its own scale, joined by rails; lit on the sun side."""
    out = []
    tops = []
    for i, (x, y) in enumerate(feet):
        s = rng.uniform(0.92, 1.08)
        lean = rng.uniform(-0.05, 0.05)
        h = post_h * s
        w = width * (post_h / 60) ** 0.6
        tx = x + lean * h
        pts = [(x - w / 2, y + 2), (tx - w / 2, y - h), (tx + w / 2, y - h - w * 0.6), (x + w / 2, y + 2)]
        tops.append((x, y, tx, h))
        side = w * 0.35 if sun_x > x else -w * 0.35
        out.append(_poly(pts, wood))
        out.append(_poly([(x + side - w * 0.15, y + 1), (tx + side - w * 0.15, y - h - (w * 0.6 if side > 0 else 0)),
                          (tx + side + w * 0.15, y - h - (w * 0.6 if side > 0 else 0) * 0.5), (x + side + w * 0.15, y + 1)],
                         lit, ' fill-opacity="0.8"'))
    rail = []
    for (x0, y0, t0, h0), (x1, y1, t1, h1) in zip(tops, tops[1:]):
        for r in rails:
            th = max(2.5, h0 * 0.07)
            a = (x0 + (t0 - x0) * r, y0 - h0 * r + rng.uniform(-1.5, 1.5))
            b = (x1 + (t1 - x1) * r, y1 - h1 * r + rng.uniform(-1.5, 1.5))
            rail.append(_poly([(a[0], a[1] - th), (b[0], b[1] - th), (b[0], b[1] + th * 0.4), (a[0], a[1] + th * 0.4)],
                              wood))
            rail.append(_poly([(a[0], a[1] - th), (b[0], b[1] - th), (b[0], b[1] - th * 0.45), (a[0], a[1] - th * 0.45)],
                              lit, ' fill-opacity="0.7"'))
    # Rails sit in front of the posts' backs, behind nothing: draw posts, then rails, then post fronts again.
    return "".join(out) + "".join(rail) + "".join(out[1::2])


def rowboat(x, water, length, hull, inner, lit, facing=1, oars=True, reflect=0.3):
    """A small wooden rowboat lying on the water, bow toward `facing`: its side above the waterline, the inside
    showing over the far gunwale, a seat, an oar; mirrored below."""
    L, f = length, facing
    h = L * 0.16
    bow = (x + f * L / 2, water - h * 1.35)
    stern = (x - f * L / 2, water - h * 1.05)
    side = (f'<path d="M{stern[0]:.1f},{stern[1]:.1f} Q{x:.1f},{water - h * 0.85:.1f} {bow[0]:.1f},{bow[1]:.1f} '
            f'Q{x + f * L * 0.42:.1f},{water - h * 0.1:.1f} {x + f * L * 0.25:.1f},{water:.1f} '
            f'L{x - f * L * 0.4:.1f},{water:.1f} Q{x - f * L * 0.5:.1f},{water - h * 0.4:.1f} {stern[0]:.1f},{stern[1]:.1f} Z" '
            f'fill="{hull}"/>')
    rim = (f'<path d="M{stern[0]:.1f},{stern[1]:.1f} Q{x:.1f},{water - h * 1.55:.1f} {bow[0]:.1f},{bow[1]:.1f} '
           f'Q{x:.1f},{water - h * 0.85:.1f} {stern[0]:.1f},{stern[1]:.1f} Z" fill="{inner}"/>')
    strake = (f'<path d="M{stern[0]:.1f},{stern[1] + h * 0.18:.1f} Q{x:.1f},{water - h * 0.62:.1f} '
              f'{bow[0] - f * L * 0.02:.1f},{bow[1] + h * 0.2:.1f}" fill="none" stroke="{lit}" '
              f'stroke-width="{max(1.2, h * 0.09):.1f}" stroke-opacity="0.7"/>')
    seat = _poly([(x - L * 0.06, water - h * 1.02), (x + L * 0.06, water - h * 1.02), (x + L * 0.06, water - h * 1.12),
                  (x - L * 0.06, water - h * 1.12)], lit)
    oar = ""
    if oars:
        oar = (f'<path d="M{x - f * L * 0.05:.1f},{water - h * 1.1:.1f} L{x - f * L * 0.38:.1f},{water + h * 0.15:.1f}" '
               f'stroke="{hull}" stroke-width="{max(1.5, h * 0.1):.1f}" stroke-linecap="round"/>'
               f'<ellipse cx="{x - f * L * 0.4:.1f}" cy="{water + h * 0.05:.1f}" rx="{L * 0.05:.1f}" ry="{h * 0.12:.1f}" '
               f'fill="{hull}"/>')
    body = rim + side + strake + seat
    ring = (f'<ellipse cx="{x:.1f}" cy="{water + 1:.1f}" rx="{L * 0.58:.1f}" ry="{h * 0.16:.1f}" fill="none" '
            f'stroke="{lit}" stroke-opacity="0.25" stroke-width="1.2"/>')
    return _mirror(body, water, reflect, 0.7) + body + oar + ring


def junk(x, water, size, hull, sail, sail_dark, lit, facing=1, reflect=0.28):
    """A Ha Long junk: a low wooden hull with a raised stern, two battened sails (fan-shaped, ribbed), on the
    water; mirrored below."""
    s, f = size, facing
    hull_pts = [(x - f * s * 0.55, water - s * 0.2), (x - f * s * 0.5, water - s * 0.05), (x + f * s * 0.42, water),
                (x + f * s * 0.62, water - s * 0.12), (x + f * s * 0.58, water - s * 0.15), (x - f * s * 0.3, water - s * 0.12)]
    out = [_poly(hull_pts, hull)]
    out.append(_poly([(x - f * s * 0.55, water - s * 0.2), (x - f * s * 0.3, water - s * 0.12),
                      (x + f * s * 0.58, water - s * 0.15), (x + f * s * 0.56, water - s * 0.13),
                      (x - f * s * 0.3, water - s * 0.1), (x - f * s * 0.53, water - s * 0.16)], lit, ' fill-opacity="0.6"'))
    # A cabin.
    out.append(_poly([(x - f * s * 0.32, water - s * 0.12), (x - f * s * 0.3, water - s * 0.22),
                      (x + f * s * 0.05, water - s * 0.22), (x + f * s * 0.08, water - s * 0.13)], _mix(hull, lit, 0.25)))
    for mast_x, tall, wide in ((x + f * s * 0.2, s * 0.95, s * 0.42), (x - f * s * 0.18, s * 0.75, s * 0.34)):
        foot = water - s * 0.2
        out.append(f'<path d="M{mast_x:.1f},{water - s * 0.1:.1f} L{mast_x:.1f},{foot - tall:.1f}" stroke="{hull}" '
                   f'stroke-width="{max(1.2, s * 0.012):.1f}"/>')
        # The sail: leech curved out, battens across.
        top_l = (mast_x - f * wide * 0.15, foot - tall * 0.98)
        top_r = (mast_x + f * wide * 0.55, foot - tall * 0.9)
        bot_r = (mast_x + f * wide, foot - tall * 0.12)
        bot_l = (mast_x - f * wide * 0.12, foot - tall * 0.1)
        out.append(f'<path d="M{top_l[0]:.1f},{top_l[1]:.1f} L{top_r[0]:.1f},{top_r[1]:.1f} '
                   f'Q{mast_x + f * wide * 1.05:.1f},{foot - tall * 0.55:.1f} {bot_r[0]:.1f},{bot_r[1]:.1f} '
                   f'L{bot_l[0]:.1f},{bot_l[1]:.1f} Z" fill="{sail}"/>')
        for k in range(1, 6):
            t = k / 6
            ya = top_l[1] + (bot_l[1] - top_l[1]) * t
            xa = top_l[0] + (bot_l[0] - top_l[0]) * t
            xb = mast_x + f * wide * (0.55 + 0.47 * math.sin(t * math.pi * 0.5) ** 0.7)
            yb = top_r[1] + (bot_r[1] - top_r[1]) * t
            out.append(f'<path d="M{xa:.1f},{ya:.1f} L{xb:.1f},{yb:.1f}" stroke="{sail_dark}" '
                       f'stroke-width="{max(1.0, s * 0.01):.1f}"/>')
    body = "".join(out)
    return _mirror(body, water, reflect, 0.75) + body


def hydrangeas(rng, x, base, w, h, leaf, leaf_lit, flowers, sun_x):
    """A hydrangea bush: dark leafy mass, round flower heads on and above it, each lit on the sun side, with a few
    florets picked out."""
    out = []
    toward = 1 if sun_x > x else -1
    for _ in range(9):
        cx = x + rng.uniform(-0.45, 0.45) * w
        cy = base - rng.uniform(0.15, 0.55) * h
        r = rng.uniform(0.18, 0.28) * w
        out.append(f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r:.1f}" fill="{leaf}"/>')
        out.append(f'<circle cx="{cx + toward * r * 0.3:.1f}" cy="{cy - r * 0.3:.1f}" r="{r * 0.6:.1f}" fill="{leaf_lit}" '
                   f'fill-opacity="0.5"/>')
    heads = []
    for _ in range(rng.randint(5, 8)):
        cx = x + rng.uniform(-0.42, 0.42) * w
        cy = base - rng.uniform(0.35, 0.95) * h
        heads.append((cy, cx, rng.uniform(0.1, 0.15) * w, rng.choice(flowers)))
    for cy, cx, r, (dark, light) in sorted(heads):
        out.append(f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r:.1f}" fill="{dark}"/>')
        out.append(f'<circle cx="{cx + toward * r * 0.25:.1f}" cy="{cy - r * 0.25:.1f}" r="{r * 0.7:.1f}" fill="{light}" '
                   f'fill-opacity="0.75"/>')
        for _ in range(7):
            a = rng.uniform(0, math.tau)
            d = r * rng.uniform(0.1, 0.8)
            fx, fy = cx + math.cos(a) * d, cy + math.sin(a) * d
            q = r * 0.13
            out.append(f'<path d="M{fx - q:.1f},{fy:.1f} L{fx:.1f},{fy - q:.1f} L{fx + q:.1f},{fy:.1f} L{fx:.1f},{fy + q:.1f} Z" '
                       f'fill="{_mix(light, "#ffffff", 0.35)}" fill-opacity="0.8"/>')
    return "".join(out)


def float_lanterns(rng, spots, paper, glow, water_far, reflect=0.5):
    """Paper lotus lanterns floating on the river (hoa dang): a candle's glow on the water, the cup of petals, its
    flame, a long trembling streak of light under it. Each (x, y, size)."""
    out = []
    for i, (x, y, s) in enumerate(spots):
        gid = f"fl{i}"
        out.append(f'<radialGradient id="{gid}"><stop offset="0" stop-color="{glow}" stop-opacity="0.55"/>'
                   f'<stop offset="1" stop-color="{glow}" stop-opacity="0"/></radialGradient>')
        out.append(f'<ellipse cx="{x:.1f}" cy="{y:.1f}" rx="{s * 2.6:.1f}" ry="{s * 0.7:.1f}" fill="url(#{gid})"/>')
        # The streak of light below it, broken into dashes.
        yy = y + s * 0.4
        for k in range(5):
            ww = s * (0.9 - k * 0.12) * rng.uniform(0.8, 1.2)
            out.append(f'<rect x="{x - ww / 2 + rng.uniform(-1, 1) * s * 0.15:.1f}" y="{yy:.1f}" width="{ww:.1f}" '
                       f'height="{max(1.0, s * 0.08):.1f}" fill="{glow}" fill-opacity="{reflect * (1 - k * 0.18):.2f}"/>')
            yy += s * 0.28 * (1 + k * 0.3)
        petals = []
        for k, a in enumerate((-0.95, -0.5, 0, 0.5, 0.95)):
            px = x + a * s * 0.62
            tip = y - s * (0.75 - abs(a) * 0.3)
            petals.append(f'<path d="M{px - s * 0.22:.1f},{y:.1f} Q{px - s * 0.18:.1f},{tip + s * 0.2:.1f} {px:.1f},{tip:.1f} '
                          f'Q{px + s * 0.18:.1f},{tip + s * 0.2:.1f} {px + s * 0.22:.1f},{y:.1f} Z" '
                          f'fill="{paper[k % len(paper)]}"/>')
        out.append("".join(petals))
        out.append(f'<ellipse cx="{x:.1f}" cy="{y:.1f}" rx="{s * 0.8:.1f}" ry="{s * 0.16:.1f}" fill="{water_far}" '
                   f'fill-opacity="0.6"/>')
        out.append(f'<ellipse cx="{x:.1f}" cy="{y - s * 0.62:.1f}" rx="{s * 0.07:.1f}" ry="{s * 0.16:.1f}" fill="#fff4c8"/>')
    return "".join(out)


def gravestones(rng, spots, stone, lit, ground, moon_x):
    """Old gravestones (x, foot, width, height): rounded or cross-topped, leaning a little, lit on the moon side,
    sunk in the ground with a dark lip at the foot."""
    out = []
    for x, y, w, h in spots:
        lean = rng.uniform(-6, 6)
        kind = rng.random()
        g = []
        if kind < 0.6:
            g.append(f'<path d="M{x - w / 2:.1f},{y + 2:.1f} L{x - w / 2:.1f},{y - h + w / 2:.1f} '
                     f'A{w / 2:.1f},{w / 2:.1f} 0 0 1 {x + w / 2:.1f},{y - h + w / 2:.1f} L{x + w / 2:.1f},{y + 2:.1f} Z" '
                     f'fill="{stone}"/>')
            side = 1 if moon_x > x else -1
            g.append(f'<path d="M{x + side * w * 0.5:.1f},{y:.1f} L{x + side * w * 0.5:.1f},{y - h + w / 2:.1f} '
                     f'A{w / 2:.1f},{w / 2:.1f} 0 0 {1 if side > 0 else 0} {x + side * w * 0.2:.1f},{y - h + w * 0.04:.1f} '
                     f'L{x + side * w * 0.3:.1f},{y:.1f} Z" fill="{lit}" fill-opacity="0.6"/>')
            g.append(f'<rect x="{x - w * 0.22:.1f}" y="{y - h * 0.62:.1f}" width="{w * 0.44:.1f}" height="{max(1.2, h * 0.05):.1f}" '
                     f'fill="{ground}" fill-opacity="0.5"/>')
        else:
            t = w * 0.28
            g.append(_poly([(x - t / 2, y + 2), (x - t / 2, y - h * 0.62), (x - w * 0.45, y - h * 0.62),
                            (x - w * 0.45, y - h * 0.62 - t), (x - t / 2, y - h * 0.62 - t), (x - t / 2, y - h),
                            (x + t / 2, y - h), (x + t / 2, y - h * 0.62 - t), (x + w * 0.45, y - h * 0.62 - t),
                            (x + w * 0.45, y - h * 0.62), (x + t / 2, y - h * 0.62), (x + t / 2, y + 2)], stone))
        out.append(f'<g transform="rotate({lean:.1f},{x:.1f},{y:.1f})">{"".join(g)}</g>')
        out.append(shadow(x, y + 1, w * 0.75, max(2, w * 0.12), ground, 0.8))
    return "".join(out)


def iron_fence(feet, height, colour, gap=11.0):
    """A wrought-iron graveyard fence between feet (x, y): spear-topped bars, two rails; broken where a gap is."""
    out = []
    for (x0, y0), (x1, y1) in zip(feet, feet[1:]):
        n = max(2, int(abs(x1 - x0) / gap))
        for i in range(n + 1):
            t = i / n
            x, y = x0 + (x1 - x0) * t, y0 + (y1 - y0) * t
            out.append(f'<path d="M{x:.1f},{y + 2:.1f} L{x:.1f},{y - height:.1f}" stroke="{colour}" stroke-width="2.2"/>')
            out.append(_poly([(x - 2.6, y - height), (x, y - height - 7), (x + 2.6, y - height)], colour))
        for r in (0.25, 0.82):
            out.append(f'<path d="M{x0:.1f},{y0 - height * r:.1f} L{x1:.1f},{y1 - height * r:.1f}" stroke="{colour}" '
                       f'stroke-width="2.6"/>')
        out.append(f'<rect x="{x0 - 4:.1f}" y="{y0 - height - 10:.1f}" width="8" height="{height + 12:.1f}" fill="{colour}"/>')
    x, y = feet[-1]
    out.append(f'<rect x="{x - 4:.1f}" y="{y - height - 10:.1f}" width="8" height="{height + 12:.1f}" fill="{colour}"/>')
    return "".join(out)


def tent(x, base, w, h, cloth, cloth_dark, glow, ground, snow=None):
    """A ridge tent pitched on the shore, lit from inside: its door open toward us, warm light spilling onto the
    ground, guy lines pegged out."""
    out = [shadow(x + w * 0.1, base + 2, w * 0.7, h * 0.1, ground, 0.7)]
    out.append(f'<radialGradient id="tentglow"><stop offset="0" stop-color="{glow}" stop-opacity="0.55"/>'
               f'<stop offset="1" stop-color="{glow}" stop-opacity="0"/></radialGradient>')
    out.append(f'<ellipse cx="{x:.1f}" cy="{base + h * 0.1:.1f}" rx="{w * 1.3:.1f}" ry="{h * 0.35:.1f}" fill="url(#tentglow)"/>')
    apex = (x + w * 0.08, base - h)
    out.append(_poly([(x - w / 2, base), apex, (x + w * 0.62, base - h * 0.08), (x + w * 0.5, base)], cloth_dark))
    out.append(_poly([(x - w / 2, base), apex, (x + w * 0.18, base)], cloth))
    out.append(_poly([(x - w * 0.16, base), (x - w * 0.02, base - h * 0.62), (x + w * 0.1, base)], glow))
    out.append(_poly([(x - w * 0.16, base), (x - w * 0.02, base - h * 0.62), (x - w * 0.08, base)], cloth, ' fill-opacity="0.6"'))
    for gx in (x - w * 0.85, x + w * 0.95):
        out.append(f'<path d="M{apex[0]:.1f},{apex[1]:.1f} L{gx:.1f},{base:.1f}" stroke="{cloth_dark}" stroke-width="0.8" '
                   f'stroke-opacity="0.6"/>')
    if snow:
        out.append(f'<path d="M{x - w:.1f},{base + 1:.1f} Q{x:.1f},{base - h * 0.08:.1f} {x + w:.1f},{base + 1:.1f} Z" '
                   f'fill="{snow}"/>')
    return "".join(out)


def driftwood(x, y, L, wood, lit, ground, sun_x, angle=-4.0):
    """A bleached log lying on the sand: a long trunk, a broken branch stub, root knobs at one end, its shadow."""
    t = L * 0.07
    out = [shadow(x, y + t * 0.6, L * 0.55, t * 0.5, ground, 0.55)]
    body = (f'<path d="M{x - L / 2:.1f},{y - t * 0.4:.1f} Q{x:.1f},{y - t * 1.3:.1f} {x + L / 2:.1f},{y - t * 0.7:.1f} '
            f'L{x + L / 2 + t * 0.3:.1f},{y:.1f} Q{x:.1f},{y + t * 0.4:.1f} {x - L / 2:.1f},{y + t * 0.3:.1f} Z" fill="{wood}"/>')
    top = (f'<path d="M{x - L / 2:.1f},{y - t * 0.4:.1f} Q{x:.1f},{y - t * 1.3:.1f} {x + L / 2:.1f},{y - t * 0.7:.1f} '
           f'Q{x:.1f},{y - t * 0.7:.1f} {x - L / 2:.1f},{y - t * 0.1:.1f} Z" fill="{lit}" fill-opacity="0.8"/>')
    stub = _poly([(x + L * 0.1, y - t * 0.85), (x + L * 0.2, y - t * 2.6), (x + L * 0.23, y - t * 2.4), (x + L * 0.17, y - t * 0.8)],
                 wood)
    knob = (f'<path d="M{x - L / 2:.1f},{y:.1f} L{x - L / 2 - t * 1.6:.1f},{y - t * 1.4:.1f}" stroke="{wood}" stroke-width="{t * 0.3:.1f}" '
            f'stroke-linecap="round"/><path d="M{x - L / 2:.1f},{y:.1f} L{x - L / 2 - t * 1.8:.1f},{y + t * 0.3:.1f}" '
            f'stroke="{wood}" stroke-width="{t * 0.25:.1f}" stroke-linecap="round"/>')
    out.append(f'<g transform="rotate({angle},{x:.1f},{y:.1f})">{body}{top}{stub}{knob}</g>')
    return "".join(out)


def sandcastle(x, base, s, sand, sand_lit, sand_dark, flag, bucket, sun_x):
    """A sandcastle: a keep and two towers with battlements, a flag, a pail tipped over beside it."""
    toward = 1 if sun_x > x else -1
    out = [shadow(x - toward * s * 0.3, base + 2, s * 1.1, s * 0.12, sand_dark, 0.45)]

    def tower(cx, w, h):
        g = [_poly([(cx - w / 2, base), (cx - w / 2 * 0.9, base - h), (cx + w / 2 * 0.9, base - h), (cx + w / 2, base)], sand)]
        g.append(_poly([(cx + toward * w * 0.05, base), (cx + toward * w * 0.05, base - h),
                        (cx + toward * w / 2 * 0.9, base - h), (cx + toward * w / 2, base)], sand_lit))
        k = 4
        for i in range(k):
            if i % 2 == 0:
                x0 = cx - w / 2 * 0.9 + i * w * 0.9 / (k - 1) * 0.75
                g.append(f'<rect x="{x0:.1f}" y="{base - h - w * 0.18:.1f}" width="{w * 0.2:.1f}" height="{w * 0.19:.1f}" fill="{sand}"/>')
        g.append(f'<rect x="{cx - w * 0.1:.1f}" y="{base - h * 0.55:.1f}" width="{w * 0.2:.1f}" height="{h * 0.2:.1f}" rx="{w * 0.1:.1f}" '
                 f'fill="{sand_dark}"/>')
        return "".join(g)

    out.append(tower(x - s * 0.55, s * 0.4, s * 0.55))
    out.append(tower(x + s * 0.55, s * 0.4, s * 0.5))
    out.append(tower(x, s * 0.62, s * 0.8))
    out.append(f'<path d="M{x:.1f},{base - s * 0.92:.1f} L{x:.1f},{base - s * 1.25:.1f}" stroke="{sand_dark}" stroke-width="1.6"/>')
    out.append(_poly([(x, base - s * 1.25), (x + s * 0.22, base - s * 1.18), (x, base - s * 1.1)], flag))
    bx = x + s * 1.25
    if bucket:
        out.append(f'<g transform="rotate(-24,{bx:.1f},{base:.1f})">' +
                   _poly([(bx - s * 0.18, base), (bx - s * 0.13, base - s * 0.34), (bx + s * 0.13, base - s * 0.34), (bx + s * 0.18, base)],
                         bucket) + "</g>")
    return "".join(out)


def bench(x, base, w, wood, iron, lit, ground):
    """A park bench, wet in the rain: iron legs, slatted seat and back, its shadow."""
    h = w * 0.42
    out = [shadow(x, base + 1, w * 0.55, h * 0.08, ground, 0.6)]
    for lx in (x - w * 0.4, x + w * 0.4):
        out.append(f'<path d="M{lx:.1f},{base:.1f} L{lx:.1f},{base - h * 0.95:.1f}" stroke="{iron}" stroke-width="{w * 0.03:.1f}"/>')
    for k in range(2):
        y = base - h * (0.45 + 0.04 * k)
        out.append(f'<rect x="{x - w / 2:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h * 0.05:.1f}" fill="{wood}"/>')
    for k in range(3):
        y = base - h * (0.65 + 0.11 * k)
        out.append(f'<rect x="{x - w / 2:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h * 0.07:.1f}" fill="{wood}"/>')
        out.append(f'<rect x="{x - w / 2:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h * 0.02:.1f}" fill="{lit}" fill-opacity="0.8"/>')
    return "".join(out)


def bollards(xs, base, h, colour, lit):
    out = []
    for x in xs:
        w = h * 0.22
        out.append(f'<rect x="{x - w / 2:.1f}" y="{base - h:.1f}" width="{w:.1f}" height="{h:.1f}" rx="{w * 0.4:.1f}" fill="{colour}"/>')
        out.append(f'<rect x="{x - w / 2:.1f}" y="{base - h * 0.8:.1f}" width="{w:.1f}" height="{h * 0.08:.1f}" fill="{lit}"/>')
    return "".join(out)


def leaf_piles(rng, spots, colours, ground):
    """Fallen leaves heaped in drifts (x, y, width): low mounds speckled with single leaves."""
    out = []
    for x, y, w in spots:
        h = w * 0.18
        out.append(f'<path d="M{x - w / 2:.1f},{y:.1f} Q{x - w * 0.2:.1f},{y - h * 1.4:.1f} {x:.1f},{y - h:.1f} '
                   f'Q{x + w * 0.25:.1f},{y - h * 1.3:.1f} {x + w / 2:.1f},{y:.1f} Z" fill="{colours[0]}"/>')
        for _ in range(int(w / 3)):
            lx = x + rng.uniform(-0.48, 0.48) * w
            top = y - h * (1 - (2 * (lx - x) / w) ** 2) * 1.05
            ly = rng.uniform(top, y)
            r = rng.uniform(2.2, 4.2)
            a = rng.uniform(0, 180)
            out.append(f'<ellipse cx="{lx:.1f}" cy="{ly:.1f}" rx="{r:.1f}" ry="{r * 0.45:.1f}" transform="rotate({a:.0f},{lx:.1f},{ly:.1f})" '
                       f'fill="{rng.choice(colours[1:])}"/>')
        out.append(shadow(x, y + 1, w * 0.52, h * 0.15, ground, 0.4))
    return "".join(out)


def hedge(x0, x1, base, h, leaf, leaf_lit, leaf_dark, sun_x):
    """A trimmed box hedge from x0 to x1: a flat top, lit along the top and the sun end, its foot in shade."""
    out = [f'<rect x="{x0:.1f}" y="{base - h:.1f}" width="{x1 - x0:.1f}" height="{h:.1f}" rx="{h * 0.25:.1f}" fill="{leaf}"/>',
           f'<rect x="{x0 + 2:.1f}" y="{base - h:.1f}" width="{x1 - x0 - 4:.1f}" height="{h * 0.28:.1f}" rx="{h * 0.14:.1f}" '
           f'fill="{leaf_lit}"/>',
           f'<rect x="{x0:.1f}" y="{base - h * 0.2:.1f}" width="{x1 - x0:.1f}" height="{h * 0.2:.1f}" fill="{leaf_dark}" '
           f'fill-opacity="0.7"/>']
    # Leaf texture: short arcs across the face.
    rng = random.Random(int(x0 * 7 + base))
    for _ in range(int((x1 - x0) / 7)):
        lx = rng.uniform(x0 + 4, x1 - 4)
        ly = rng.uniform(base - h * 0.75, base - h * 0.3)
        out.append(f'<path d="M{lx - 3:.1f},{ly:.1f} Q{lx:.1f},{ly - 3:.1f} {lx + 3:.1f},{ly:.1f}" fill="none" stroke="{leaf_lit}" '
                   f'stroke-opacity="0.5" stroke-width="1.2"/>')
    return "".join(out)


def pier(x0, y0, x1, y1, deep, wood, lit, dark, reflect=0.3, planks=11):
    """A wooden landing stage running from the near corner (x0, y0, `deep` wide) out over the water to (x1, y1,
    narrower with distance): planks across, piles under it standing in the water (as tall as the deck is high there,
    shorter far off), each with its reflection."""
    out = []
    w0, w1 = deep, deep * 0.35
    deck = [(x0, y0), (x1, y1), (x1 + w1, y1 + w1 * 0.12), (x0 + w0, y0 + w0 * 0.12)]
    for k in range(5):
        t = k / 4
        wd = w0 + (w1 - w0) * t
        for side in (0.08, 0.9):
            px = x0 + (x1 - x0) * t + wd * side
            py = y0 + (y1 - y0) * t + wd * 0.12 * side
            ph = wd * 0.2
            pw = max(2.5, wd * 0.035)
            pile = f'<rect x="{px - pw / 2:.1f}" y="{py:.1f}" width="{pw:.1f}" height="{ph:.1f}" fill="{dark}"/>'
            out.append(_mirror(pile, py + ph, reflect, 0.9) + pile)
    out.append(_poly(deck, wood))
    for k in range(planks):
        t = k / planks
        ax, ay = x0 + (x1 - x0) * t, y0 + (y1 - y0) * t
        wd = w0 + (w1 - w0) * t
        out.append(f'<path d="M{ax:.1f},{ay:.1f} L{ax + wd:.1f},{ay + wd * 0.12:.1f}" stroke="{dark}" '
                   f'stroke-width="{1.8 - t:.1f}" stroke-opacity="0.7"/>')
    out.append(f'<path d="M{x0:.1f},{y0:.1f} L{x1:.1f},{y1:.1f}" stroke="{lit}" stroke-width="2" stroke-opacity="0.8"/>')
    out.append(_poly([deck[3], deck[2], (deck[2][0], deck[2][1] + w1 * 0.06), (deck[3][0], deck[3][1] + w0 * 0.06)], dark))
    return "".join(out)


def stalagmites(rng, spots, rock_c, lit, sun_x, water=None, reflect=0.3):
    """Cave stalagmites (x, foot, width, height): tapering wet cones, lit on the side toward the cave mouth."""
    out = []
    for x, base, w, h in spots:
        tip = (x + rng.uniform(-0.15, 0.15) * w, base - h)
        body = (f'<path d="M{x - w / 2:.1f},{base:.1f} C{x - w * 0.5:.1f},{base - h * 0.45:.1f} {tip[0] - w * 0.2:.1f},{tip[1] + h * 0.15:.1f} '
                f'{tip[0]:.1f},{tip[1]:.1f} C{tip[0] + w * 0.2:.1f},{tip[1] + h * 0.15:.1f} {x + w * 0.5:.1f},{base - h * 0.45:.1f} '
                f'{x + w / 2:.1f},{base:.1f} Z" fill="{rock_c}"/>')
        side = 1 if sun_x > x else -1
        body += (f'<path d="M{x + side * w * 0.05:.1f},{base:.1f} L{tip[0]:.1f},{tip[1]:.1f} '
                 f'Q{x + side * w * 0.3:.1f},{base - h * 0.5:.1f} {x + side * w / 2:.1f},{base:.1f} Z" fill="{lit}" fill-opacity="0.6"/>')
        for k in range(3):
            ry = base - h * (0.25 + k * 0.2)
            rw = w * (0.5 - k * 0.12)
            body += f'<path d="M{x - rw / 2:.1f},{ry:.1f} Q{x:.1f},{ry + 3:.1f} {x + rw / 2:.1f},{ry:.1f}" fill="none" stroke="{lit}" stroke-opacity="0.3"/>'
        if water:
            out.append(_mirror(body, base, reflect))
        out.append(body)
    return "".join(out)


def lantern_string(rng, x0, y0, x1, y1, sag, n, colours, glow, cord):
    """A string of paper lanterns hung across: a sagging cord, round lanterns with a warm glow, ribs, tassels."""
    out = [f'<path d="M{x0:.1f},{y0:.1f} Q{(x0 + x1) / 2:.1f},{(y0 + y1) / 2 + sag * 2:.1f} {x1:.1f},{y1:.1f}" fill="none" '
           f'stroke="{cord}" stroke-width="1.4"/>']
    for k in range(1, n + 1):
        t = k / (n + 1)
        x = (1 - t) ** 2 * x0 + 2 * (1 - t) * t * (x0 + x1) / 2 + t * t * x1
        y = (1 - t) ** 2 * y0 + 2 * (1 - t) * t * ((y0 + y1) / 2 + sag * 2) + t * t * y1
        r = rng.uniform(9, 13)
        c = rng.choice(colours)
        out.append(f'<circle cx="{x:.1f}" cy="{y + r + 4:.1f}" r="{r * 2.4:.1f}" fill="{glow}" fill-opacity="0.12"/>')
        out.append(f'<path d="M{x:.1f},{y:.1f} L{x:.1f},{y + 4:.1f}" stroke="{cord}" stroke-width="1.2"/>')
        out.append(f'<ellipse cx="{x:.1f}" cy="{y + r + 4:.1f}" rx="{r:.1f}" ry="{r * 1.1:.1f}" fill="{c}"/>')
        out.append(f'<ellipse cx="{x:.1f}" cy="{y + r + 4:.1f}" rx="{r * 0.45:.1f}" ry="{r * 1.05:.1f}" fill="{glow}" fill-opacity="0.45"/>')
        out.append(f'<rect x="{x - r * 0.45:.1f}" y="{y + 3:.1f}" width="{r * 0.9:.1f}" height="2.5" fill="{cord}"/>')
        out.append(f'<rect x="{x - r * 0.45:.1f}" y="{y + 2 * r + 3.5:.1f}" width="{r * 0.9:.1f}" height="2.5" fill="{cord}"/>')
        out.append(f'<path d="M{x:.1f},{y + 2 * r + 6:.1f} L{x:.1f},{y + 2 * r + 15:.1f}" stroke="{c}" stroke-width="1.6"/>')
    return "".join(out)


def floating_rock(rng, x, top, w, depth, top_c, lit, dark, sun_x):
    """A stone broken off and drifting in the sky: a flat uneven top, a jagged cone hanging under it, lit on the sun
    side, the underside in shade, a few loose pebbles drifting below."""
    n = 9
    rim = [(x - w / 2 + w * i / n, top + rng.uniform(-3, 3) * (0 < i < n)) for i in range(n + 1)]
    under = []
    for i in range(1, n):
        t = i / n
        d = depth * (1 - abs(t - 0.5) * 2) ** 0.8 * rng.uniform(0.8, 1.15)
        under.append((x - w / 2 + w * t + rng.uniform(-4, 4), top + max(8.0, d)))
    body = rim + under[::-1]
    out = [_poly(body, dark)]
    toward = 1 if sun_x > x else -1
    tip = max(under, key=lambda p: p[1])
    if toward < 0:
        face = [rim[0]] + [p for p in under if p[0] <= tip[0]] + [tip, (tip[0] + w * 0.05, top + depth * 0.2)]
    else:
        face = [rim[-1]] + [p for p in under[::-1] if p[0] >= tip[0]] + [tip, (tip[0] - w * 0.05, top + depth * 0.2)]
    out.append(_poly(face, lit, ' fill-opacity="0.75"'))
    out.append(_poly(rim + [(x + w / 2, top + 7), (x - w / 2, top + 7)], top_c))
    for k in range(3):
        px = tip[0] + rng.uniform(-w * 0.2, w * 0.2)
        py = tip[1] + 14 + k * 16 + rng.uniform(0, 8)
        r = max(2.0, w * 0.02 * (1 - k * 0.25))
        out.append(_poly([(px - r, py), (px, py - r * 1.2), (px + r, py), (px, py + r)], dark))
    return "".join(out)


def put(s, svg, before=None):
    """Lays `svg` into the picture: over everything drawn (inside the front part of a picture whose water moves), or
    before `before`."""
    at = s.find(before) if before else -1
    if at < 0 and 'id="front"' in s and not re.search(r'id="(sway|ground)"', s):
        # A picture whose water moves (scene/parts.rs): what stands in front of the water goes inside its front part,
        # or the moving water would be drawn over it.
        at = s.rfind("</g>", 0, s.find('<g id="grain"'))
    if at < 0:
        at = s.find('<g id="grain"')
    if at < 0:
        at = s.rfind("<rect", 0, s.rfind("</svg>")) if 'filter="url(#grain)"' in s else s.rfind("</svg>")
    return s[:at] + svg + s[at:]


SCENES = {}


def scene(fn):
    SCENES[fn.__name__] = fn
    return fn


def run(name, path):
    s = open(path, encoding="utf-8").read()
    s, report = SCENES[name](s, random.Random(name + "-fore"))
    open(path, "w", encoding="utf-8", newline="").write(s)
    print(name, report)
