# Trees for the theme pictures, each its own: the kind (spruce, fir, gappy pine, umbrella pine, oak, oval broadleaf,
# poplar, birch, bare winter tree, tropical canopy) and, inside a kind, height, width, lean, how its crown is broken
# up. Drawn standing at (x, base), `s` × 300 tall for a spruce (the others near that), lit on the side facing the
# light (`light`: 1 = the light on its right) with its shadow on the ground away from it. Returns SVG elements.
import math

KINDS = ("spruce", "fir", "gappy", "umbrella", "oak", "oval", "poplar", "birch", "bare", "canopy")


def _hex(c):
    return tuple(int(c[i:i + 2], 16) for i in (1, 3, 5))


def mix(a, b, t):
    a, b = _hex(a), _hex(b)
    return "#%02x%02x%02x" % tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def _shadow(x, base, w, s, light, a):
    if a <= 0:                                 # its shadow drawn by the scene (standing.py), on the ground it falls on
        return ""
    return f'<ellipse cx="{x - light * 0.35 * w:.1f}" cy="{base + 2 * s:.1f}" rx="{w * 1.2:.1f}" ry="{max(2.5, 9 * s):.1f}" fill="#0c0616" fill-opacity="{a:.2f}"/>'


def _trunk(x, base, top, w0, w1, col, bend=0.0):
    return (f'<path d="M{x - w0:.1f},{base:.1f} Q{x - w0 * 0.8 + bend:.1f},{(base + top) / 2:.1f} {x - w1 + bend:.1f},{top:.1f} '
            f'L{x + w1 + bend:.1f},{top:.1f} Q{x + w0 * 0.8 + bend:.1f},{(base + top) / 2:.1f} {x + w0:.1f},{base:.1f} Z" fill="{col}"/>')


def _conifer(rng, x, base, s, light, dark, lit, lit_a, snow, form):
    """Tiers of branches, each its own width and jagged foot. form: spruce (narrow, many tiers), fir (broad),
    gappy (few tiers, trunk showing between them, uneven sides)."""
    H = 300 * s * {"spruce": rng.uniform(0.95, 1.15), "fir": rng.uniform(0.8, 1.0), "gappy": rng.uniform(0.9, 1.1)}[form]
    wb = {"spruce": rng.uniform(40, 58), "fir": rng.uniform(66, 92), "gappy": rng.uniform(55, 80)}[form] * s
    p = rng.uniform(0.75, 1.35)
    n = {"spruce": rng.randint(8, 12), "fir": rng.randint(5, 8), "gappy": rng.randint(4, 6)}[form]
    overlap = {"spruce": 1.5, "fir": 1.35, "gappy": 0.8}[form]
    lean = rng.uniform(-0.04, 0.04)
    trunk = rng.uniform(0.05, 0.12) * H
    out, lits = [], []
    top = base - H
    span = H - trunk
    out.append(_trunk(x, base, top + span * 0.3, max(1.2, 5 * s), max(0.8, 2 * s), mix(dark, "#3a2418", 0.25)))
    for i in range(n):
        u0, u1 = i / n, min(1, (i + overlap) / n)
        ya = top + span * u0 * 0.97
        yb = min(base - trunk, top + span * u1)
        uf = (yb - top) / span
        w = wb * (0.14 + 0.86 * uf ** p)
        wl = w * rng.uniform(0.8, 1.15)        # the two sides not the same
        wr = w * rng.uniform(0.8, 1.15)
        if form == "gappy" and i > 0 and rng.random() < 0.3:
            wl *= 0.55
        ca = x + lean * H * (1 - u0)
        cb = x + lean * H * (1 - uf)
        droop = rng.uniform(3, 10) * s
        left, right = (cb - wl, yb + droop), (cb + wr, yb + droop * rng.uniform(0.6, 1.3))
        d = f"M{ca:.1f},{ya:.1f} Q{ca - wl * rng.uniform(0.3, 0.55):.1f},{(ya + yb) / 2:.1f} {left[0]:.1f},{left[1]:.1f}"
        teeth = max(3, int((wl + wr) / max(4.5, 11 * s)))
        for j in range(1, teeth + 1):
            tx = left[0] + (right[0] - left[0]) * j / teeth
            ty = yb + droop * 0.4 + (rng.uniform(2, 8) * s if j % 2 else -rng.uniform(0, 4) * s)
            d += f" L{tx:.1f},{ty:.1f}"
        d += f" Q{ca + wr * rng.uniform(0.3, 0.55):.1f},{(ya + yb) / 2:.1f} {ca:.1f},{ya:.1f} Z"
        out.append(f'<path d="{d}" fill="{dark}"/>')
        ww = wr if light > 0 else wl
        lx = cb + light * ww
        if snow:
            k = rng.uniform(0.45, 0.65)
            ys = ya + (yb - ya) * k
            sl, sr = wl * (0.2 + 0.8 * k) * 0.95, wr * (0.2 + 0.8 * k) * 0.95
            sd = f"M{ca:.1f},{ya - 0.5:.1f} Q{ca - sl * 0.5:.1f},{(ya + ys) / 2:.1f} {ca - sl:.1f},{ys + droop * 0.5:.1f}"
            for j in range(1, 6):
                tx = ca - sl + (sl + sr) * j / 6
                sd += f" Q{tx - (sl + sr) / 12:.1f},{ys + rng.uniform(2, 8) * s:.1f} {tx:.1f},{ys + rng.uniform(-1, 3) * s:.1f}"
            sd += f" L{ca + sr:.1f},{ys + droop * 0.5:.1f} Q{ca + sr * 0.5:.1f},{(ya + ys) / 2:.1f} {ca:.1f},{ya - 0.5:.1f} Z"
            out.append(f'<path d="{sd}" fill="{snow}"/>')
            hs = sl if light > 0 else sr
            out.append(f'<path d="M{ca:.1f},{ya:.1f} Q{ca - light * hs * 0.5:.1f},{(ya + ys) / 2:.1f} {ca - light * hs:.1f},{ys + droop * 0.5:.1f} L{ca - light * hs * 0.2:.1f},{ys + 2 * s:.1f} Z" fill="{mix(snow, dark, 0.22)}" fill-opacity="0.8"/>')
        else:
            inner = cb + light * ww * rng.uniform(0.66, 0.8)
            lits.append(f'<path d="M{ca + light * 0.5:.1f},{ya + 2 * s:.1f} Q{ca + light * ww * 0.45:.1f},{(ya + yb) / 2:.1f} {lx:.1f},{yb + droop - 1:.1f} L{inner:.1f},{yb + droop * 0.4:.1f} Q{ca + light * ww * 0.36:.1f},{(ya + yb) / 2 + 2 * s:.1f} {ca + light * 0.5:.1f},{ya + 6 * s:.1f} Z" fill="{lit}" fill-opacity="{lit_a:.2f}"/>')
    return out + lits, wb


_uid = [0]


def _lobe(rng, cx, cy, rx, ry):
    """One clump of leaves: an ellipse whose edge is broken into small scallops, smooth (quadratic through midpoints)."""
    n = 72
    m = rng.randint(4, 6) * 2 + 1
    ph = rng.uniform(0, 6.3)
    amp = rng.uniform(0.06, 0.09)
    pts = []
    for i in range(n):
        a = 2 * math.pi * i / n
        r = 1 - amp * (1 - abs(math.sin(m * a / 2 + ph))) + rng.uniform(-0.008, 0.008)   # rounded bumps, soft dips
        pts.append((cx + rx * r * math.cos(a), cy + ry * r * math.sin(a)))
    mid = [((pts[i][0] + pts[(i + 1) % n][0]) / 2, (pts[i][1] + pts[(i + 1) % n][1]) / 2) for i in range(n)]
    d = f"M{mid[-1][0]:.1f},{mid[-1][1]:.1f}"
    for i in range(n):
        d += f" Q{pts[i][0]:.1f},{pts[i][1]:.1f} {mid[i][0]:.1f},{mid[i][1]:.1f}"
    return d + " Z"


def _crown(rng, cx, cy, rw, rh, layout, light, dark, lit, lit_a):
    """A leafy crown in the box (cx, cy) ± (rw, rh): a few big clumps, the lower ones in front, each lit on its edge
    facing the light and up, dark where the clump above or beside it shades it; the whole kept inside the crown's
    own outline (a clip), its underside in shade."""
    lobes = []
    if layout == "column":                     # poplar: clumps up a narrow column
        k = rng.randint(5, 7)
        for i in range(k):
            t = i / (k - 1)
            w = rw * (0.55 + 0.45 * math.sin(math.pi * (0.15 + 0.75 * t)))
            lobes.append((cx + rng.uniform(-0.15, 0.15) * rw, cy - rh * 0.85 + 1.4 * rh * t, w * rng.uniform(0.85, 1.05), rh / k * 2.4))
        lobes.append((cx, cy, rw * 0.85, rh * 0.8))
    elif layout == "flat":                     # umbrella pine, tropical canopy: a wide flat cloud of clumps
        k = rng.randint(4, 6)
        for i in range(k):
            t = (i + 0.5) / k
            lobes.append((cx - rw + 2 * rw * t + rng.uniform(-0.08, 0.08) * rw, cy + rng.uniform(-0.35, 0.25) * rh, rw / k * rng.uniform(1.3, 1.7), rh * rng.uniform(0.55, 0.8)))
        lobes.append((cx, cy - 0.35 * rh, rw * 0.45, rh * 0.6))
    else:                                      # dome (oak) or oval: a core and clumps round its top and sides
        lobes.append((cx, cy + 0.12 * rh, rw * 0.78, rh * 0.75))
        k = rng.randint(5, 8)
        for i in range(k):
            a = math.pi * (1.05 + 0.9 * (i + rng.uniform(0.2, 0.8)) / k)       # round the upper arc, left to right
            r = min(rw, rh) * rng.uniform(0.36, 0.5)
            lobes.append((cx + math.cos(a) * rw * 0.62, cy + math.sin(a) * rh * 0.6, r * rw / min(rw, rh) * 0.85, r * rh / min(rw, rh) * 0.85))
        for _ in range(rng.randint(2, 3)):     # lower clumps hanging in front
            lobes.append((cx + rng.uniform(-0.55, 0.55) * rw, cy + rng.uniform(0.25, 0.5) * rh, rw * rng.uniform(0.3, 0.42), rh * rng.uniform(0.28, 0.38)))
    lobes.sort(key=lambda l: l[1])
    paths = [_lobe(rng, *l) for l in lobes]
    _uid[0] += 1
    cid = f"tc{_uid[0]}"
    out = [f'<clipPath id="{cid}">' + "".join(f'<path d="{p}"/>' for p in paths) + '</clipPath>']
    out.append(f'<g clip-path="url(#{cid})">')
    out.append(f'<rect x="{cx - rw * 1.6:.1f}" y="{cy - rh * 1.6:.1f}" width="{rw * 3.2:.1f}" height="{rh * 3.2:.1f}" fill="{dark}"/>')
    for (lx, ly, rx, ry), p in zip(lobes, paths):
        facing = max(0.0, min(1.0, 0.5 + 0.5 * (light * (lx - cx) / rw - (ly - cy) / rh)))   # out towards the light, up
        out.append(f'<path d="{p}" fill="{lit}" fill-opacity="{lit_a * (0.35 + 0.65 * facing):.2f}"/>')
        dx, dy = -light * 0.16 * rx, 0.2 * ry
        out.append(f'<path d="{p}" fill="{dark}" transform="translate({dx:.1f},{dy:.1f})"/>')
    shade = mix(dark, "#000000", 0.3)
    out.append(f'<ellipse cx="{cx - light * 0.25 * rw:.1f}" cy="{cy + rh * 0.95:.1f}" rx="{rw * 1.05:.1f}" ry="{rh * 0.5:.1f}" fill="{shade}" fill-opacity="0.45"/>')
    out.append('</g>')
    return out


def _branches(rng, x, y, ang, ln, w, depth, col, out):
    """A bare tree's limbs: each forking into two or three thinner, shorter ones."""
    x2, y2 = x + math.sin(ang) * ln, y - math.cos(ang) * ln
    bend = rng.uniform(-0.15, 0.15) * ln
    out.append(f'<path d="M{x:.1f},{y:.1f} Q{(x + x2) / 2 + bend:.1f},{(y + y2) / 2:.1f} {x2:.1f},{y2:.1f}" stroke="{col}" stroke-width="{w:.2f}" stroke-linecap="round" fill="none"/>')
    if depth == 0 or w < 0.5:
        return
    for _ in range(rng.choice((2, 2, 3))):
        a = ang * 0.6 + rng.uniform(-0.7, 0.7)     # limbs spread but the tree keeps growing up, not over
        _branches(rng, x2, y2, max(-1.1, min(1.1, a)), ln * rng.uniform(0.6, 0.78), w * 0.62, depth - 1, col, out)


def tree(kind, rng, x, base, s, light, dark, lit, lit_a=0.5, shadow_a=0.25, snow=None, bark=None):
    """One tree of `kind`. `dark`, `lit`: its colours in this light (the crown's body, the rim facing the light)."""
    out = []
    if kind in ("spruce", "fir", "gappy"):
        body, wb = _conifer(rng, x, base, s, light, dark, lit, lit_a, snow, kind)
        return [_shadow(x, base, wb, s, light, shadow_a)] + body
    bark_c = bark or mix(dark, "#2a1a10", 0.35)
    if kind == "umbrella":
        H = 300 * s * rng.uniform(0.85, 1.05)
        bend = rng.uniform(0.06, 0.14) * H * rng.choice((-1, 1))
        top = base - H * 0.78
        out.append(_shadow(x, base, 60 * s, s, light, shadow_a))
        out.append(_trunk(x, base, top, max(1.5, 6 * s), max(1, 2.5 * s), bark_c, bend))
        out += _crown(rng, x + bend, top - 0.06 * H, rng.uniform(80, 110) * s, rng.uniform(22, 30) * s, "flat", light, dark, lit, lit_a)
        return out
    if kind in ("oak", "oval", "canopy", "poplar"):
        H = 300 * s * {"oak": rng.uniform(0.72, 0.9), "oval": rng.uniform(0.8, 0.98), "canopy": rng.uniform(0.6, 0.8), "poplar": rng.uniform(1.0, 1.2)}[kind]
        rw = {"oak": rng.uniform(0.42, 0.52), "oval": rng.uniform(0.27, 0.33), "canopy": rng.uniform(0.5, 0.62), "poplar": rng.uniform(0.11, 0.14)}[kind] * H
        bottom = {"oak": rng.uniform(0.28, 0.36), "oval": rng.uniform(0.24, 0.32), "canopy": rng.uniform(0.55, 0.65), "poplar": rng.uniform(0.1, 0.16)}[kind]
        rh = H * (1 - bottom) / 2
        cy = base - H + rh
        lean = rng.uniform(-0.05, 0.05) * H
        out.append(_shadow(x, base, rw * 0.8, s, light, shadow_a))
        tw = max(1.4, {"oak": 8, "oval": 6, "canopy": 6, "poplar": 5}[kind] * s)
        out.append(_trunk(x, base + 1, cy, tw, tw * 0.45, bark_c, lean * 0.6))
        # Root flare
        out.append(f'<path d="M{x - tw * 2:.1f},{base + 1:.1f} Q{x - tw:.1f},{base - tw * 0.4:.1f} {x - tw * 0.8:.1f},{base - tw * 2.5:.1f} L{x + tw * 0.8:.1f},{base - tw * 2.5:.1f} Q{x + tw:.1f},{base - tw * 0.4:.1f} {x + tw * 2:.1f},{base + 1:.1f} Z" fill="{bark_c}"/>')
        layout = {"oak": "dome", "oval": "dome", "canopy": "flat", "poplar": "column"}[kind]
        out += _crown(rng, x + lean, cy, rw, rh, layout, light, dark, lit, lit_a)
        return out
    if kind == "birch":
        H = 300 * s * rng.uniform(0.85, 1.05)
        trunk_c = bark or mix("#e8e4dc", dark, 0.15)
        out.append(_shadow(x, base, 40 * s, s, light, shadow_a))
        bend = rng.uniform(-0.08, 0.08) * H
        tw = max(1.2, 4.5 * s)
        if snow is None:                        # in leaf: a narrow crown high up, the white trunk showing long below it
            out.append(_trunk(x, base, base - H * 0.9, tw, tw * 0.35, trunk_c, bend))
            for i in range(int(5 + 5 * s)):
                t = rng.uniform(0.05, 0.5)
                yy = base - t * H
                out.append(f'<rect x="{x + bend * t - tw * 0.9:.1f}" y="{yy:.1f}" width="{tw * rng.uniform(0.6, 1.4):.1f}" height="{max(0.6, 1.4 * s):.1f}" fill="{dark}" fill-opacity="0.75"/>')
            rh = H * rng.uniform(0.3, 0.36)
            out += _crown(rng, x + bend * 0.8, base - H + rh, H * rng.uniform(0.17, 0.22), rh, "dome", light, dark, lit, lit_a)
        else:
            out.append(_trunk(x, base, base - H * 0.95, tw, tw * 0.3, trunk_c, bend))
            br = []
            for _ in range(5):
                _branches(rng, x + bend * 0.6, base - H * rng.uniform(0.45, 0.8), rng.uniform(-0.9, 0.9), H * 0.22, max(0.5, 1.6 * s), 3, mix(trunk_c, dark, 0.35), br)
            out += br
        return out
    if kind == "bare":
        H = 300 * s * rng.uniform(0.75, 0.95)
        col = bark or dark
        out.append(_shadow(x, base, 50 * s, s, light, shadow_a))
        br = []
        _branches(rng, x, base, rng.uniform(-0.08, 0.08), H * 0.42, max(1.5, 8 * s), 5, col, br)
        out += br
        if snow:
            out.append(f'<path d="M{x - 7 * s:.1f},{base - H * 0.42:.1f} Q{x:.1f},{base - H * 0.44:.1f} {x + 7 * s:.1f},{base - H * 0.42:.1f}" stroke="{snow}" stroke-width="{max(0.8, 3 * s):.1f}" fill="none"/>')
        return out
    raise ValueError(kind)
