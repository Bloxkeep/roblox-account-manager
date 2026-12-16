# Marks the parts of a redrawn picture that move on their own (scene/parts.rs, live/water.rs): everything standing in
# front of the water (or floating on it) in <g id="front">, and the film grain over everything, if it has one, as
# id="grain". A picture whose grass sways also gets the grass and flowers that bend in the wind in <g id="sway"> and
# the near ground that hides their roots in <g id="ground">. The water itself is what is left under them.
# Run once per picture:
#   python dev/scenes/layers.py dalat scenes/scene-dalat.svg
import re, sys

PARTS = {
    # Where each part opens: the text that opens it, or the index of the picture's top-level element (as `children`
    # counts them: gradients and clips too). `glints`: painted glints taken off (the moving layer draws its own).
    "sunset": dict(glints=r'(<rect x="[\d.]+" y="[\d.]+" width="[\d.]+" height="2\.4" rx="1\.2" fill="#ffe2b0" fill-opacity="0\.3"/>)+',
                   front='<g id="shore">', sway='<path d="M992.3,952.2 ', ground='<path d="M0,855 L26.7,856.4 '),
    "aurora": dict(front=429),
    "city": dict(front=983),
    "dalat": dict(front=79),
    "fuji": dict(front=76),
    "halong": dict(front=97),
    "hoian": dict(front=843),
    "jungle": dict(front=250),
    "newyear": dict(front=525),
    "nightbeach": dict(front=375),
    "phongnha": dict(front=95),
    "skylanterns": dict(front=650),
    "summer": dict(front=292),
    "valentine": dict(front=267),
    "koipond": dict(front=164),
    "waterlilies": dict(front=1992),
}

GRAIN = r'<rect width="1600" height="1000" filter="url\(#grain\)"[^>]*/>'


def children(s):
    """Where each top-level element of the root <svg> starts."""
    m = re.search(r"<svg\b[^>]*>", s)
    tag = re.compile(r'<(/?)([\w:.-]+)((?:[^>"\']|"[^"]*"|\'[^\']*\')*?)(/?)>|<!--.*?-->', re.S)
    depth, out = 0, []
    for t in tag.finditer(s, m.end()):
        if t.group(0).startswith("<!--"):
            continue
        if t.group(1):
            if depth == 0:
                break
            depth -= 1
        else:
            if depth == 0:
                out.append(t.start())
            if not t.group(4):
                depth += 1
    return out


def main(name, path):
    s = open(path, encoding="utf-8").read()
    if 'id="front"' in s:
        sys.exit(f"{path}: already split")
    p = PARTS[name]
    if "glints" in p:
        s, n = re.subn(p["glints"], "", s, count=1)
        if n != 1:
            sys.exit(f"{path}: painted glints not found")
    grain = re.search(GRAIN, s)
    at = lambda k: children(s)[p[k]] if isinstance(p[k], int) else s.index(p[k])
    cuts = [("front", at("front"))] + [(k, at(k)) for k in ("sway", "ground") if k in p]
    end = grain.start() if grain else s.rindex("</svg>")
    ends = [c for _, c in cuts[1:]] + [end]
    assert all(a < b for (_, a), b in zip(cuts, ends)), "parts out of order"
    out, last = [], 0
    for (k, a), b in zip(cuts, ends):
        out += [s[last:a], f'<g id="{k}">', s[a:b], "</g>"]
        last = b
    out += [f'<g id="grain">{grain.group(0)}</g>', s[grain.end():]] if grain else [s[end:]]
    open(path, "w", encoding="utf-8", newline="").write("".join(out))
    print(name, "split:", ", ".join(k for k, _ in cuts), "+ grain" if grain else "")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
