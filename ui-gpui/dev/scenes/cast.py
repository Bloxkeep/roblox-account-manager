# Shadows of built things and of a lone tree under one light: a house's shadow is its footprint dragged away from
# the light, the eaves' line at the walls' share of its height and the ridge's point at the whole of it; a tree's
# is the long tapered one standing.py gives trees. The shade side of each house is the side away from the light.
#
#   python dev/scenes/cast.py christmas SCENE.svg
import math
import re
import sys

from forest import hexrgb


def _unit(x, y):
    n = math.hypot(x, y) or 1.0
    return x / n, y / n


def _mix(a, b, t):
    a, b = hexrgb(a), hexrgb(b)
    return "#" + "".join(f"{round(a[i] + (b[i] - a[i]) * t):02x}" for i in range(3))


_fades = []


def fading(d, start, end, shade, alpha):
    """A shadow, darkest at the foot of what casts it, half as dark at its far end."""
    gid = f"sf{len(_fades)}"
    _fades.append(f'<linearGradient id="{gid}" gradientUnits="userSpaceOnUse" x1="{start[0]:.1f}" y1="{start[1]:.1f}" '
                  f'x2="{end[0]:.1f}" y2="{end[1]:.1f}"><stop offset="0" stop-color="{shade}" stop-opacity="{alpha:.2f}"/>'
                  f'<stop offset="1" stop-color="{shade}" stop-opacity="{alpha * 0.45:.2f}"/></linearGradient>')
    return f'<path d="{d}" fill="url(#{gid})"/>'


def reach(light, x, base, H, length):
    dx, dy = _unit(x - light[0], max(40.0, base - light[1]))
    return (x + dx * H * length, base + dy * H * length)


def house_shadow(light, x0, x1, base, wall, roof, length, eave=None, ridge=None):
    """The ground shadow of a gabled house: wall height `wall`, ridge `roof` above the eaves."""
    lx, ly = light
    cx = (x0 + x1) / 2
    dx, dy = _unit(cx - lx, max(40.0, base - ly))
    L = (wall + roof) * length
    e = wall / (wall + roof)
    ex0, ex1 = eave or (x0, x1)
    rx = ridge if ridge is not None else cx

    def p(x, t):
        return f"{x + dx * L * t:.1f},{base + dy * L * t:.1f}"
    return f"M{x0:.1f},{base:.1f} L{x1:.1f},{base:.1f} L{p(ex1, e)} L{p(rx, 1)} L{p(ex0, e)} Z"


def tree_shadow(light, x, base, H, crown, length, trunk):
    lx, ly = light
    dx, dy = _unit(x - lx, max(40.0, base - ly))
    L = H * length
    px, py = -dy, dx * 0.5
    w = crown * 0.5

    def at(a, b):
        return f"{x + dx * L * a + px * b:.1f},{base + dy * L * a + py * b:.1f}"
    return (f"M{at(0, trunk)} Q{at(0.2, w * 0.7)} {at(0.5, w)} Q{at(0.95, w * 0.95)} {at(1, 0)} "
            f"Q{at(0.95, -w * 0.95)} {at(0.5, -w)} Q{at(0.2, -w * 0.7)} {at(0, -trunk)} Z")


def drift(x0, x1, base, h, fill, n=7):
    """A low bank of snow along a wall's foot, in the ground's own colour, its top uneven."""
    o = h * 0.4
    d = f"M{x0 - o:.1f},{base + 2:.1f}"
    for i in range(1, n + 1):
        x = x0 - o + (x1 - x0 + 2 * o) * i / n
        top = base - h * (0.55 + 0.45 * math.sin(i * 2.3) ** 2)
        d += f" Q{x - (x1 - x0 + 2 * o) / n / 2:.1f},{top:.1f} {x:.1f},{base - h * (0.4 if i < n else 0):.1f}"
    d += f" L{x1 + o:.1f},{base + 2:.1f} Z"
    return f'<path d="{d}" fill="{fill}"/>'


def christmas(s):
    light = (288, 180)
    shade, alpha = "#3c4c78", 0.3
    hill, hill_clip = "#7389b2", "c_s23548"
    near, near_clip = "#9cb0cf", "c_s117638"
    length = 0.3
    edits = []

    # The village: each house a wall rect, a darker strip on one side, a roof and its snow. The strip goes to the
    # side away from the moon (the right), each house gets its shadow on the hill and snow banked at its foot.
    for m in re.finditer(r'<rect x="([\d.]+)" y="([\d.]+)" width="([\d.]+)" height="([\d.]+)" fill="#3a3048" fill-opacity="1"/>'
                         r'<rect x="([\d.]+)" y="([\d.]+)" width="([\d.]+)" height="([\d.]+)" fill="#2c2436" fill-opacity="0.5"/>'
                         r'<path d="M([\d.]+),([\d.]+) L([\d.]+),[\d.]+ L([\d.]+),([\d.]+) Z"', s):
        x, y, w, h = (float(m.group(i)) for i in (1, 2, 3, 4))
        sw = float(m.group(7))
        ex0, eave_y, ex1, rx, ry = (float(m.group(i)) for i in (9, 10, 11, 12, 13))
        base = y + h
        strip_at = m.start(5) - len('<rect x="')
        strip_end = m.end(8) + len('" fill="#2c2436" fill-opacity="0.5"/>')
        edits.append((strip_at, strip_end, f'<rect x="{x + w - sw:.1f}" y="{y}" width="{sw}" height="{h}" fill="#2c2436" fill-opacity="0.5"/>'))
        sh = house_shadow(light, x, x + w, base, base - eave_y, eave_y - ry, length, (ex0, ex1), rx)
        edits.append((m.start(), m.start(), f'<g clip-path="url(#{hill_clip})">' +
                      fading(sh, ((ex0 + ex1) / 2, base), reach(light, (ex0 + ex1) / 2, base, base - ry, length), shade, alpha) + '</g>'))
        banks = drift(x, x + w, base, max(2.5, h * 0.12), _mix(hill, shade, alpha * 0.6))
        edits.append((strip_end, strip_end, f'<g clip-path="url(#{hill_clip})">{banks}</g>'))

    # The church tower: lit on the moon's side, shaded on the other; its long shadow on the hill.
    t = re.search(r'<rect x="802" y="567.1" width="28" height="120" fill="#3a3048" fill-opacity="1"/>', s)
    sh = house_shadow(light, 802, 830, 687.1, 120, 57, length, ridge=816)
    edits.append((t.start(), t.start(), f'<g clip-path="url(#{hill_clip})">' +
                  fading(sh, (816, 687.1), reach(light, 816, 687.1, 177, length), shade, alpha) + '</g>'))
    edits.append((t.end(), t.end(), f'<rect x="816" y="567.1" width="14" height="120" fill="#2c2436" fill-opacity="0.5"/>'))

    # The cabin: the moon is behind it, so its shadow comes towards us over the snow, the windows' light falling
    # into it; snow banked along its foot, in shade.
    glow = s.find('<circle cx="327" cy="839.1"')
    cab = house_shadow(light, 274, 494, 825.1, 825.1 - 733.1, 733.1 - 635.1, length, (249, 519), 384)
    edits.append((glow, glow, drift(274, 494, 825.1, 8, _mix(near, shade, alpha * 0.6)) +
                  f'<g clip-path="url(#{near_clip})">' + fading(cab, (384, 825.1), reach(light, 384, 825.1, 190, length), shade, alpha) + '</g>'))

    # The big tree and its presents stand on the front snow's edge: their shadows lie on that snow, drawn over it
    # (the tree's foot is behind it already).
    front = re.search(r'<path d="(M0,1000 L0,933.5[^"]+)" fill="#b8c8de"[^>]*/>', s)
    tree = tree_shadow(light, 1120, 936, 366, 372, length, 6)
    gifts = "".join(
        f'<path d="{house_shadow(light, gx, gx + gw, 936, gh, 0.01, 0.5)}" fill="{shade}" fill-opacity="{alpha}"/>'
        for gx, gw, gh in ((1030, 40, 30), (1083, 34, 26), (1137, 46, 34), (1195, 30, 22)))
    edits.append((front.end(), front.end(),
                  f'<clipPath id="c_front"><path d="{front.group(1)}"/></clipPath><g clip-path="url(#c_front)">' +
                  fading(tree, (1120, 936), reach(light, 1120, 936, 366, length), shade, alpha) + f'{gifts}'
                  f'<ellipse cx="1120" cy="938" rx="170" ry="6" fill="{shade}" fill-opacity="{alpha * 0.8:.2f}"/></g>'))

    # Holly at the bottom corners: a soft shade where it meets the snow.
    for hx, hy in ((240, 985), (1376, 990)):
        at = s.find(f'<path d="M{hx},{hy} L')
        edits.append((at, at, f'<ellipse cx="{hx + 14}" cy="{hy + 2}" rx="70" ry="7" fill="{shade}" fill-opacity="{alpha * 0.8:.2f}"/>'))

    for a, b, text in sorted(edits, key=lambda e: (e[0], e[1]), reverse=True):
        s = s[:a] + text + s[b:]
    at = s.find(">", s.find("<svg")) + 1
    return s[:at] + "<defs>" + "".join(_fades) + "</defs>" + s[at:]


def summer(s):
    """The umbrella's shadow lay towards the sun (1184,170); it goes to the side away from it, with the pole's."""
    old = re.search(r'<path d="(M1126,878 L1120\.5,884\.2[^"]+)" fill="#b8925e" fill-opacity="0\.6"/>', s)
    foot, h = (896, 884), 190
    dx, dy = -0.45 * h, 0.12 * h              # where the canopy's shadow lands: away from the sun, towards us
    moved = f'<path transform="translate({dx - 70:.1f},{dy + 6:.1f})" d="{old.group(1)}"/>'
    pole = (f'<path d="M{foot[0] - 3},{foot[1]} L{foot[0] - 0.45 * 234 - 2:.1f},{foot[1] + 0.12 * 234:.1f} '
            f'L{foot[0] - 0.45 * 234 + 2:.1f},{foot[1] + 0.12 * 234 + 1:.1f} L{foot[0] + 3},{foot[1]} Z"/>')
    return s[:old.start()] + f'<g id="cast" fill="#b8925e" opacity="0.6">{moved}{pole}</g>' + s[old.end():]


def flametree(s):
    """The bike stands in the sun (256,160) beside the tree's shade: its shadow lies to its right, not under it."""
    old = re.search(r'<path d="M1216,922 [^"]+" fill="#8a7050" fill-opacity="0\.3"/>', s)
    return s[:old.start()] + '<g id="cast" transform="translate(40,6)">' + old.group(0) + '</g>' + s[old.end():]


def laid(svg, foot, x, sun, reach, shade, alpha):
    """The shadow of whatever `svg` draws, standing at `foot` (y) near `x`: each point laid on the ground away from
    the sun, as far again as `reach` times its height, the depth part foreshortened; drawn in one shade."""
    dx, dy = _unit(x - sun[0], foot - sun[1])
    kx, ky = dx * reach, dy * reach * 0.35
    flat = re.sub(r'(fill|stroke)="#[0-9a-f]{6}"', rf'\1="{shade}"', svg)
    flat = re.sub(r'(fill|stroke):#[0-9a-f]{6}', rf'\1:{shade}', flat)
    return (f'<g opacity="{alpha}"><g transform="matrix(1,0,{-kx:.3f},{-ky:.3f},{kx * foot:.1f},{foot * (1 + ky):.1f})">'
            f'{flat}</g></g>')


def savanna(s):
    """A low sun (960,550) behind the herd: the giraffes and the small acacia cast long shadows away from it, like
    the big acacia's; the elephants stand in the waterhole and show in it."""
    sun, shade, alpha = (960, 550), "#5a2a2a", 0.3
    reach = 1.6                                  # a low sun: shadows longer than what casts them
    edits = []
    for start, end_at, foot, x in ((24073, 25632, 725.7, 417), (25632, 27199, 727.6, 492)):
        a = s.find('<path d="M404.6,680.7') if x == 417 else s.find('<path d="M505.1,691.6')
        b = s.find('<path d="M505.1,691.6') if x == 417 else s.find('<rect x="840.1"')
        edits.append((a, a, laid(s[a:b], foot, x, sun, reach, shade, alpha)))
    a = s.find('<g transform="translate(704.0,723.2) scale(-0.3,0.3)">')
    b = s.find('</g>', a) + 4
    edits.append((a, a, laid(s[a:b], 723.2, 704, sun, reach, shade, alpha)))
    # The elephants, mirrored about their feet, seen only on the water.
    a = s.find('<rect x="840.1"')
    b = s.find('/>', s.find('<path d="M896.2,755 L897.5,760"')) + 2
    water = re.search(r'<path d="(M1182,764 [^"]+)" fill="#f6c88e"', s).group(1)
    edits.append((b, b, f'<clipPath id="c_hole"><path d="{water}"/></clipPath><g id="cast" clip-path="url(#c_hole)">'
                        f'<g transform="matrix(1,0,0,-1,0,{2 * 767})" opacity="0.35">{s[a:b]}</g></g>'))
    for p, q, text in sorted(edits, reverse=True):
        s = s[:p] + text + s[q:]
    return s


def terraces(s):
    """Sun at (1216,200), high: the small trees and the stilt house cast short shadows away from it on the terraces
    (the house's floor on its stilts lets light under it)."""
    sun, shade, alpha, reach = (1216, 200), "#4a5a22", 0.3, 0.7
    edits = []
    for m in re.finditer(r'<rect x="([\d.]+)" y="([\d.]+)" width="([\d.]+)" height="([\d.]+)" fill="#(?:7a6440|5a4630)"[^>]*/>'
                         r'(?:<circle [^>]*/>){6}', s):
        x = float(m.group(1)) + float(m.group(3)) / 2
        foot = float(m.group(2)) + float(m.group(4))
        trunk_and_crown = re.sub(r'<circle [^>]*fill-opacity="0\.[58]"[^>]*/>', "", m.group(0))
        edits.append((m.start(), laid(trunk_and_crown, foot, x, sun, reach, shade, alpha)))
    a = s.find('<rect x="1081.6" y="680.6"')
    b = s.find('<rect x="989.9" y="716.6"')
    house = re.sub(r'<path [^>]*fill="none"[^>]*/>', "", s[a:b])     # the ridge line casts nothing
    edits.append((a, laid(house, 708.2, 1125, sun, reach, shade, alpha)))
    for p, text in sorted(edits, reverse=True):
        s = s[:p] + text + s[p:]
    return _mark(s)


def _mark(s):
    at = s.find(">", s.find("<svg")) + 1
    return s[:at] + '<g id="cast"/>' + s[at:]


def halloween(s):
    """The full moon (1056,300) is the one light: the pumpkins and the gravestones cast shadows away from it."""
    moon, shade, alpha, reach = (1056, 300), "#07020c", 0.45, 0.6
    edits = []
    stem = [m.start() for m in re.finditer(r'<path d="[^"]+" fill="#4a5a2a"', s)]
    tips = [m.end() for m in re.finditer(r'<path d="[^"]+" fill="#e8964a"[^>]*/>', s)]
    for a, b in zip(stem, tips):
        part = s[a:b]
        ys = [float(y) for y in re.findall(r'[ML]([-\d.]+),([-\d.]+)', part) for y in [y[1]]]
        xs = [float(x) for x, _ in re.findall(r'[ML]([-\d.]+),([-\d.]+)', part)]
        edits.append((a, laid(part, max(ys), (min(xs) + max(xs)) / 2, moon, reach, shade, alpha)))
    stones = list(re.finditer(r'<path d="M([\d.]+),([\d.]+) L[^"]+" fill="#342040"[^>]*/><path d="[^"]+" fill="#6a4a6a"[^>]*/>', s))
    for m in stones:
        x = float(m.group(1)) + 14
        edits.append((m.start(), laid(m.group(0), float(m.group(2)), x, moon, reach, shade, alpha)))
    for p, text in sorted(edits, reverse=True):
        s = s[:p] + text + s[p:]
    return _mark(s)


SCENES = {"christmas": christmas, "summer": summer, "flametree": flametree, "savanna": savanna, "terraces": terraces, "halloween": halloween}


if __name__ == "__main__":
    name, path = sys.argv[1], sys.argv[2]
    s = open(path, encoding="utf-8").read()
    if "c_front" in s or 'id="cast"' in s:
        sys.exit(f"{path}: already done")
    open(path, "w", encoding="utf-8", newline="").write(SCENES[name](s))
    print(name, "shadows cast")
