# What the scene scripts share: an SVG being written (defs and body), smooth curves through points, gradients and the
# grain filter. Each scene script writes one scene-<id>.svg for Inkscape to open, check and export.


def smooth(pts, close=True):
    """Catmull-Rom through the points, as cubic Béziers."""
    n = len(pts)
    seq = pts[-1:] + pts + pts[:2] if close else [pts[0]] + pts + [pts[-1]]
    d = f"M{pts[0][0]:.1f},{pts[0][1]:.1f}"
    for i in range(n if close else n - 1):
        p0, p1, p2, p3 = seq[i], seq[i + 1], seq[i + 2], seq[i + 3]
        c1 = (p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6)
        d += f" C{c1[0]:.1f},{c1[1]:.1f} {c2[0]:.1f},{c2[1]:.1f} {p2[0]:.1f},{p2[1]:.1f}"
    return d + (" Z" if close else "")


def shade(hexc, f):
    """A colour lighter (f > 0, towards white) or darker (f < 0)."""
    r, g, b = (int(hexc[i:i + 2], 16) for i in (1, 3, 5))
    m = (lambda v: min(255, int(v + (255 - v) * f))) if f > 0 else (lambda v: int(v * (1 + f)))
    return f"#{m(r):02x}{m(g):02x}{m(b):02x}"


class Svg:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.defs, self.body = [], []

    def add(self, s):
        self.body.append(s)

    def lin(self, id, stops, x1=0, y1=0, x2=0, y2=1, units="objectBoundingBox"):
        st = "".join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"/>' for o, c, a in stops)
        self.defs.append(f'<linearGradient id="{id}" gradientUnits="{units}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">{st}</linearGradient>')

    def rad(self, id, stops, cx=0.5, cy=0.5, r=0.5, fx=None, fy=None, units="objectBoundingBox"):
        st = "".join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"/>' for o, c, a in stops)
        f = f' fx="{fx}" fy="{fy}"' if fx is not None else ""
        self.defs.append(f'<radialGradient id="{id}" gradientUnits="{units}" cx="{cx}" cy="{cy}" r="{r}"{f}>{st}</radialGradient>')

    def grain(self, id="grain", tint=(1, 0.98, 0.7), strength=0.38, freq=1.4, seed=3):
        """Fine light specks laid over a shape, in its outline only (the risograph texture of the references)."""
        r, g, b = tint
        self.defs.append(
            f'<filter id="{id}" x="0" y="0" width="1" height="1" color-interpolation-filters="sRGB">'
            f'<feTurbulence type="fractalNoise" baseFrequency="{freq}" numOctaves="1" seed="{seed}" result="n"/>'
            f'<feColorMatrix in="n" type="matrix" values="0 0 0 0 {r}  0 0 0 0 {g}  0 0 0 0 {b}  0 0 0 -3.2 1.62" result="l"/>'
            f'<feComposite in="l" in2="SourceGraphic" operator="in" result="l1"/>'
            f'<feComponentTransfer in="l1" result="l2"><feFuncA type="linear" slope="{strength}"/></feComponentTransfer>'
            f'<feMerge><feMergeNode in="SourceGraphic"/><feMergeNode in="l2"/></feMerge></filter>')

    def save(self, path):
        svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{self.w}" height="{self.h}" viewBox="0 0 {self.w} {self.h}">'
               f'<defs>{"".join(self.defs)}</defs>{"".join(self.body)}</svg>')
        open(path, "w", encoding="utf-8").write(svg)
