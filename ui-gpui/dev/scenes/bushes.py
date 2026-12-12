# Hedges that are not stamped: the picture's hedges were rows of one bush, copied (59 times in Kites) with the same
# loaf and the same leaf balls. Each copy is regrown here from its own seed in the same three greens: its own
# width, height and balls along its top, each ball lit on the side facing the sun (the sun's side worked out per
# bush, since some stand left of it), and each hedge gets one shadow on the grass, away from the sun.
#
#   python dev/scenes/bushes.py kites SCENE.svg
import math
import random
import re
import sys

STAMP = re.compile(r'<g transform="translate\(([-\d.]+),([-\d.]+)\) scale\(([-\d.]+),([-\d.]+)\)">'
                   r'(<path d="M -99\.0,0 Q -103\.5.*?)</g>', re.S)
SCENES = {"kites": dict(sun=(192, 130), shade="#1f4a26", alpha=0.22)}


def ball(rng, cx, cy, r):
    """A leafy ball: a round outline of small bumps, the same drawing the hedges had."""
    n = rng.randint(10, 13)
    ph = rng.uniform(0, math.tau)
    pts = []
    for i in range(2 * n + 1):
        a = ph + math.pi * i / n
        k = 1.0 if i % 2 == 0 else rng.uniform(1.06, 1.12)
        pts.append((cx + r * k * math.cos(a), cy + r * k * math.sin(a)))
    d = f"M {pts[0][0]:.1f},{pts[0][1]:.1f}"
    for i in range(1, len(pts) - 1, 2):
        d += f" Q {pts[i][0]:.1f},{pts[i][1]:.1f} {pts[i + 1][0]:.1f},{pts[i + 1][1]:.1f}"
    return d + " Z"


def bush(rng, fills, lit_x):
    """lit_x: which way (in the bush's own x) the light comes from, -1..1."""
    dark, mid, light = fills
    W = rng.uniform(80, 112)
    H = rng.uniform(38, 56)
    top = -H
    body = (f'<path d="M {-W:.1f},0 Q {-W * 1.05:.1f},{top * 0.8:.1f} {-W * 0.5:.1f},{top:.1f} '
            f'L {W * 0.5:.1f},{top:.1f} Q {W * 1.05:.1f},{top * 0.8:.1f} {W:.1f},0 Z" style="fill:{dark}"/>')
    balls = []
    for _ in range(rng.randint(7, 12)):
        x = rng.uniform(-0.8, 0.8) * W
        y = top * rng.uniform(0.55, 1.0) * (1 - 0.45 * (x / W) ** 2)
        r = rng.uniform(10, 18) * H / 48
        balls.append((y, x, r))
    balls.sort()                                     # higher balls behind lower ones
    lx, ly = lit_x, -0.8                             # towards the light: up, and to its side
    n = math.hypot(lx, ly)
    lx, ly = lx / n, ly / n
    out = [body]
    out += [f'<path d="{ball(rng, x, y, r)}" style="fill:{dark}"/>' for y, x, r in balls]
    # The lit part of each ball: a smaller ball moved towards the light; the one or two highest on the sun's side catch a highlight.
    out += [f'<path d="{ball(rng, x + lx * r * 0.3, y + ly * r * 0.3, r * 0.72)}" style="fill:{mid}"/>' for y, x, r in balls]
    for y, x, r in sorted(balls, key=lambda b: b[0] - b[1] * lx * 0.3)[:rng.randint(1, 2)]:
        out.append(f'<path d="{ball(rng, x + lx * r * 0.42, y + ly * r * 0.42, r * 0.4)}" style="fill:{light}"/>')
    return W, H, "".join(out)


def run(name, path):
    cfg = SCENES[name]
    sun_x, sun_y = cfg["sun"]
    s = open(path, encoding="utf-8").read()
    rng = random.Random(name)
    matches = list(STAMP.finditer(s))
    # Hedges: runs of stamps written one after another.
    hedges, run_ = [], []
    for m in matches:
        if run_ and s[run_[-1].end():m.start()].strip():
            hedges.append(run_)
            run_ = []
        run_.append(m)
    hedges.append(run_)
    edits = []
    for hedge in hedges:
        shadows = []
        for m in hedge:
            tx, ty, sx, sy = (float(m.group(i)) for i in (1, 2, 3, 4))
            fills = list(dict.fromkeys(re.findall(r"fill:(#[0-9a-f]{6})", m.group(5))))
            side = max(-1.0, min(1.0, (sun_x - tx) / 300))            # sun's side on screen
            W, H, art = bush(rng, fills, side * (1 if sx > 0 else -1))
            edits.append((m.start(5), m.end(5), art))
            # Its shadow on the grass: under it and away from the sun, flattened by the ground.
            dx = (tx - sun_x) / math.hypot(tx - sun_x, ty - sun_y)
            k = abs(sx)
            shadows.append(f'<ellipse cx="{tx + dx * H * k * 0.7:.1f}" cy="{ty + H * k * 0.06:.1f}" '
                           f'rx="{W * k * 1.02 + H * k * 0.4 * abs(dx):.1f}" ry="{H * k * 0.2:.1f}"/>')
        first = hedge[0].start()
        edits.append((first, first, f'<g fill="{cfg["shade"]}" opacity="{cfg["alpha"]}">' + "".join(shadows) + "</g>"))
    for a, b, text in sorted(edits, reverse=True):
        s = s[:a] + text + s[b:]
    open(path, "w", encoding="utf-8", newline="").write(s)
    print(name, "bushes regrown:", len(matches), "hedges:", len(hedges))


if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2])
