# Grass that is not stamped: the pictures held one clump of 46 blades, copied (flipped and scaled) up to 40 times
# per picture. Each copy is regrown here from its own seed in the same blade shape and the same two colours: its
# own count, spread, heights and lean, tallest in the middle and shorter at the sides, so no two clumps match.
#
#   python dev/scenes/grass.py SCENE.svg [SCENE.svg ...]
import math
import random
import re
import sys

STAMP = re.compile(r'(<g transform="[^"]*"[^>]*>)(<path d="M 115\.3,0 Q 104\.2,-52\.5.*?)</g>', re.S)


def blade(rng, x, h, lean, w, fill):
    tip = x + lean * h
    c = x + lean * h * 0.35
    return (f'<path d="M {x - w / 2:.1f},0 Q {c - w * 0.25:.1f},{-h * 0.55:.1f} {tip:.1f},{-h:.1f} '
            f'Q {c + w * 0.3:.1f},{-h * 0.55:.1f} {x + w / 2:.1f},0 Z" style="fill:{fill}"/>')


def clump(rng, fills):
    n = max(18, round(len(fills) * rng.uniform(0.6, 1.15)))
    half = 150 * rng.uniform(0.6, 1.15)          # how wide this clump spreads
    tall = 100 * rng.uniform(0.7, 1.25)          # its tallest blade
    wind = rng.uniform(-0.25, 0.25)              # a common lean, the same way for the clump
    out = []
    for _ in range(n):
        # Feet crowd the middle; blades there are the tallest.
        x = half * (rng.random() + rng.random() - 1)
        side = abs(x) / half
        h = tall * (1 - 0.6 * side ** 1.5) * rng.uniform(0.35, 1.0)
        lean = wind + x / half * 0.35 + rng.gauss(0, 0.12)
        out.append((h, blade(rng, x, h, lean, rng.uniform(6, 13), rng.choice(fills))))
    # Short blades in front of tall ones.
    out.sort(key=lambda b: -b[0])
    return "".join(p for _, p in out)


def run(path):
    s = open(path, encoding="utf-8").read()
    rng = random.Random(path.rsplit("/", 1)[-1])
    count = 0

    def regrow(m):
        nonlocal count
        count += 1
        fills = re.findall(r"fill:(#[0-9a-f]{6})", m.group(2))
        return m.group(1) + clump(rng, fills) + "</g>"
    s = STAMP.sub(regrow, s)
    open(path, "w", encoding="utf-8", newline="").write(s)
    print(path.rsplit("/", 1)[-1], "clumps regrown:", count)


if __name__ == "__main__":
    for p in sys.argv[1:]:
        run(p.replace("\\", "/"))
