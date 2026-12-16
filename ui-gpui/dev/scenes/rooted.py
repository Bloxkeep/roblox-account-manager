# Grass clumps on a hill (a group of blades and flower stems, every one's foot on the group's line y = 0) had all
# their feet on one straight line, as if the plants stood in a row on a shelf: seen on a slope the clump read as a
# strip laid flat on the ground. Each blade and stem is grown down into the ground by its own depth (its foot moves
# down, its top stays where it was, so flowers stay on their stems) and fades out over its lowest part, so the feet
# end at many depths and are lost in the ground. Reeds standing in the water at the picture's foot are left alone.
#
#   python dev/scenes/rooted.py dalat SCENE.svg
import random
import re
import sys

SCENES = {
    # bottom: clumps whose line is past this are reeds in the water; deep: the most a foot goes down, in the clump's
    # own units; fade: how far above its foot a plant starts fading out, in the same units.
    "dalat": dict(bottom=990, deep=26.0, fade=10.0),
}

GROUP = re.compile(r'<g transform="translate\(([-\d.]+),([-\d.]+)\) scale\(([-\d.]+),([-\d.]+)\)">')
# A blade: M foot-left Q … tip Q … foot-right Z, filled. A stem: M foot Q … top, stroked.
PLANT = re.compile(r'<path d="M (-?[\d.]+),0 ([^"]*)" style="(fill:(#[0-9a-fA-F]{6})|fill:none;stroke:(#[0-9a-fA-F]{6});[^"]*)"/>')
NUM = re.compile(r"-?[\d.]+")


def run(name, path):
    cfg = SCENES[name]
    s = open(path, encoding="utf-8").read()
    rng = random.Random(name + "-roots")
    grads, edits, plants = {}, [], 0

    def grad(colour, start):
        return grads.setdefault((colour.lower(), start), f"root{len(grads)}")

    def root(p):
        nonlocal plants
        x0, rest = float(p.group(1)), p.group(2)
        ys = [float(v) for v in NUM.findall(rest)[1::2]]
        top = min(ys + [0.0])
        d = rng.random() * cfg["deep"]
        start = max(0.4, min(0.95, round((1 - (d + cfg["fade"]) / (d - top)) * 20) / 20))
        plants += 1
        if p.group(4):  # a blade: both feet go down
            rest = re.sub(r"(-?[\d.]+),0 Z$", lambda m: f"{m.group(1)},{d:.1f} Z", rest.strip())
            return f'<path d="M {x0},{d:.1f} {rest}" fill="url(#{grad(p.group(4), start)})"/>'
        # a stem: its foot goes down; a hair of lean keeps its box from being 0 wide (a gradient needs a width)
        style = re.sub(r"stroke:#[0-9a-fA-F]{6}", f"stroke:url(#{grad(p.group(5), start)})", p.group(3))
        return f'<path d="M {x0 + 0.4},{d:.1f} {rest}" style="{style}"/>'

    for m in GROUP.finditer(s):
        if float(m.group(2)) > cfg["bottom"]:
            continue
        end = s.find("</g>", m.end())
        edits.append((m.end(), end, PLANT.sub(root, s[m.end():end])))
    for a, b, text in sorted(edits, reverse=True):
        s = s[:a] + text + s[b:]
    defs = "".join(f'<linearGradient id="{g}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{c}"/>'
                   f'<stop offset="{f}" stop-color="{c}"/><stop offset="1" stop-color="{c}" stop-opacity="0"/>'
                   f"</linearGradient>" for (c, f), g in grads.items())
    at = s.find(">", s.find("<svg")) + 1
    s = s[:at] + "<defs>" + defs + "</defs>" + s[at:]
    open(path, "w", encoding="utf-8", newline="").write(s)
    print(name, "plants rooted:", plants, "fades:", len(grads))


if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2])
