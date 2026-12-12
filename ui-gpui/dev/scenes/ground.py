# What a scene's shapes are, for the pictures' checks: every filled shape drawn before a point, in order, so the one a
# thing stands on (the topmost shape under its foot) can be named, and a hill's top edge read off its outline.
import re

NUM = r'-?\d+(?:\.\d+)?(?:e-?\d+)?'


def _path_points(d):
    """A path's outline as points (curves by their end points and controls: close enough for a hill)."""
    toks = re.findall(r'[MLHVCSQTAZmlhvcsqtaz]|' + NUM, d)
    pts, i, cmd, cur, start = [], 0, None, (0.0, 0.0), (0.0, 0.0)
    rings = []

    def num():
        nonlocal i
        v = float(toks[i])
        i += 1
        return v
    while i < len(toks):
        t = toks[i]
        if re.match(r'[A-Za-z]', t):
            cmd = t
            i += 1
            if cmd in 'Zz':
                if pts:
                    rings.append(pts)
                pts, cur = [], start
                continue
        rel = cmd.islower()
        c = cmd.upper()
        try:
            if c == 'M':
                x, y = num(), num()
                cur = (cur[0] + x, cur[1] + y) if rel else (x, y)
                if pts:
                    rings.append(pts)
                pts, start = [cur], cur
                cmd = 'l' if rel else 'L'
            elif c == 'L' or c == 'T':
                x, y = num(), num()
                cur = (cur[0] + x, cur[1] + y) if rel else (x, y)
                pts.append(cur)
            elif c == 'H':
                x = num()
                cur = (cur[0] + x if rel else x, cur[1])
                pts.append(cur)
            elif c == 'V':
                y = num()
                cur = (cur[0], cur[1] + y if rel else y)
                pts.append(cur)
            elif c in 'CSQ':
                n = {'C': 3, 'S': 2, 'Q': 2}[c]
                vals = [(num(), num()) for _ in range(n)]
                if rel:
                    vals = [(cur[0] + a, cur[1] + b) for a, b in vals]
                pts.extend(vals[:-1][::max(1, len(vals) - 1)])
                cur = vals[-1]
                pts.append(cur)
            elif c == 'A':
                vals = [num() for _ in range(7)]
                cur = (cur[0] + vals[5], cur[1] + vals[6]) if rel else (vals[5], vals[6])
                pts.append(cur)
            else:
                i += 1
        except (IndexError, ValueError):
            break
    if pts:
        rings.append(pts)
    return rings


def shapes(svg):
    """Every filled shape at the top level (not inside a group's transform), in drawing order:
    (index in the file, kind, fill, rings of points)."""
    out = []
    depth = 0
    for m in re.finditer(r'<(/?)(g|path|rect|polygon|ellipse|circle)\b([^>]*?)(/?)>', svg):
        close, tag, attrs, selfclose = m.groups()
        if tag == 'g':
            if close:
                depth -= 1
            elif not selfclose:
                depth += 1
            continue
        if close or depth > 0:
            continue
        f = re.search(r'fill[=:]"?\s*([^";\s]+)', attrs)
        fill = f.group(1) if f else '#000'
        if fill == 'none':
            continue
        if tag == 'path':
            d = re.search(r'\sd="([^"]+)"', attrs)
            if not d:
                continue
            rings = _path_points(d.group(1))
        elif tag == 'rect':
            g = {k: float(v) for k, v in re.findall(r'\b(x|y|width|height)="(' + NUM + ')"', attrs)}
            x, y, w, h = g.get('x', 0), g.get('y', 0), g.get('width', 0), g.get('height', 0)
            rings = [[(x, y), (x + w, y), (x + w, y + h), (x, y + h)]]
        elif tag == 'polygon':
            p = re.search(r'points="([^"]+)"', attrs)
            v = [float(a) for a in re.findall(NUM, p.group(1))] if p else []
            rings = [list(zip(v[0::2], v[1::2]))]
        else:
            g = {k: float(v) for k, v in re.findall(r'\b(cx|cy|r|rx|ry)="(' + NUM + ')"', attrs)}
            rx, ry = g.get('rx', g.get('r', 0)), g.get('ry', g.get('r', 0))
            import math
            rings = [[(g.get('cx', 0) + rx * math.cos(a / 16 * math.pi), g.get('cy', 0) + ry * math.sin(a / 16 * math.pi)) for a in range(32)]]
        out.append((m.start(), tag, fill, rings))
    return out


def inside(pt, rings):
    x, y = pt
    c = False
    for ring in rings:
        n = len(ring)
        for i in range(n):
            (x0, y0), (x1, y1) = ring[i], ring[(i + 1) % n]
            if (y0 > y) != (y1 > y) and x < x0 + (y - y0) * (x1 - x0) / (y1 - y0):
                c = not c
    return c


def under(svg_shapes, pt, before):
    """The topmost shape drawn before `before` (a file index) that holds the point."""
    best = None
    for s in svg_shapes:
        if s[0] >= before:
            break
        if inside(pt, s[3]):
            best = s
    return best


def top_edge(rings, x0, x1, step=8):
    """A shape's top edge from x0 to x1: for each x, the highest point of its outline there."""
    pts = []
    x = x0
    while x <= x1:
        ys = []
        for ring in rings:
            n = len(ring)
            for i in range(n):
                (ax, ay), (bx, by) = ring[i], ring[(i + 1) % n]
                if (ax <= x <= bx or bx <= x <= ax) and ax != bx:
                    ys.append(ay + (by - ay) * (x - ax) / (bx - ax))
        if ys:
            pts.append((x, min(ys)))
        x += step
    return pts
