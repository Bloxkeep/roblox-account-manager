# Far forests drawn as rows of pines (a spike per tree: valley, shoulder, tip, shoulder along the ridge's top edge),
# redrawn as broadleaf woods: one to three neighbouring trees merged into a round crown, about half as high as
# their spikes, so the ridge reads as rounded canopy instead of a saw edge. Their reflections (the same edge mirrored)
# are redrawn with the same crowns.
#
#   python dev/scenes/crowns.py dalat SCENE.svg
import random
import re
import sys

SCENES = {
    # The ridges by fill, each with its reflection's fill when it has one (same points, mirrored at the waterline).
    "dalat": dict(fills=["#bcccc4", "#7fa597", "#2c5a50", "#537e74"]),
}

NUM = r"(-?[\d.]+)"


def _points(d):
    return [(float(x), float(y)) for x, y in re.findall(NUM + "," + NUM, d)]


def crowns(d, rng):
    pts = _points(d)
    # The top edge runs left to right; the path closes back along its foot.
    n = 1
    while n < len(pts) and pts[n][0] >= pts[n - 1][0] - 0.01:
        n += 1
    top, rest = pts[:n], pts[n:]
    base_y = top[0][1]
    out = [f"M{top[0][0]:.1f},{top[0][1]:.1f}"]
    i = 0
    while i + 4 < len(top):
        k = min(rng.choice((2, 3, 3, 4)), (len(top) - 1 - i) // 4)
        a, b = top[i], top[i + 4 * k]
        tips = [top[i + 4 * j + 2] for j in range(k)]
        # The crown's height: the tallest spike's rise over its valleys, lowered (a round top stands lower than a tip).
        rise = max(abs(t[1] - (a[1] + b[1]) / 2) for t in tips) * (0.42 + 0.12 * rng.random())
        sgn = -1 if tips[0][1] < a[1] else 1
        mid = (a[0] + b[0]) / 2 + (b[0] - a[0]) * (rng.random() - 0.5) * 0.15
        crest = (a[1] + b[1]) / 2 + sgn * rise
        w = b[0] - a[0]
        out.append(f"C{a[0] + w * 0.04:.1f},{a[1] + sgn * rise * 0.55:.1f} {mid - w * 0.42:.1f},{crest:.1f} {mid:.1f},{crest:.1f}")
        out.append(f"C{mid + w * 0.42:.1f},{crest:.1f} {b[0] - w * 0.04:.1f},{b[1] + sgn * rise * 0.55:.1f} {b[0]:.1f},{b[1]:.1f}")
        i += 4 * k
    for p in top[i + 1:] + rest:
        out.append(f"L{p[0]:.1f},{p[1]:.1f}")
    return " ".join(out) + " Z"


def run(name, path):
    cfg = SCENES[name]
    s = open(path, encoding="utf-8").read()
    done = 0
    for fill in cfg["fills"]:
        m = re.search(r'<path d="([^"]+)" fill="' + fill + r'"', s)
        if not m:
            continue
        # (A ridge and its reflection share a seed: the same crowns, mirrored.)
        seed = len(m.group(1)) if fill not in ("#2c5a50", "#537e74") else 2026
        s = s[:m.start(1)] + crowns(m.group(1), random.Random(seed)) + s[m.end(1):]
        done += 1
    open(path, "w", encoding="utf-8", newline="").write(s)
    print(name, "ridges given round crowns:", done)


if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2])
