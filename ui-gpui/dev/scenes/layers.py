# Marks the parts of a redrawn picture that move on their own (live/scenes_a.rs with scene.rs `Layers`): everything
# standing in front of the water in <g id="front">, the grass and flowers that bend in the wind in <g id="sway">, the
# near ground that hides their roots in <g id="ground">, and the film grain over everything as id="grain". The water
# itself is what is left under them; its flat painted glints go (the moving layer draws the sun's glitter instead).
# Run once per picture:
#   python dev/scenes/layers.py sunset scenes/scene-sunset.svg
import re, sys

PARTS = {
    # The first and last bytes of each part, found by the text that opens it.
    "sunset": dict(glints=r'(<rect x="[\d.]+" y="[\d.]+" width="[\d.]+" height="2\.4" rx="1\.2" fill="#ffe2b0" fill-opacity="0\.3"/>)+',
                   front='<g id="shore">', sway='<path d="M992.3,952.2 ', ground='<path d="M0,855 L26.7,856.4 ',
                   grain='<filter id="grain"'),
}


def main(name, path):
    s = open(path, encoding="utf-8").read()
    if 'id="sway"' in s:
        sys.exit(f"{path}: already split")
    p = PARTS[name]
    s, n = re.subn(p["glints"], "", s, count=1)
    if n != 1:
        sys.exit(f"{path}: painted glints not found")
    at = {k: s.index(p[k]) for k in ("front", "sway", "ground", "grain")}
    assert at["front"] < at["sway"] < at["ground"] < at["grain"]
    s = (s[:at["front"]] + '<g id="front">' + s[at["front"]:at["sway"]] + '</g><g id="sway">' + s[at["sway"]:at["ground"]]
         + '</g><g id="ground">' + s[at["ground"]:at["grain"]] + "</g>" + s[at["grain"]:])
    s = re.sub(r"(<rect width=\"1600\" height=\"1000\" filter=\"url\(#grain\)\"[^>]*/>)", r"<g id=\"grain\">\1</g>", s, count=1)
    if "<g id=\"grain\">" not in s:
        sys.exit(f"{path}: grain not found")
    open(path, "w", encoding="utf-8", newline="").write(s)
    print(name, "split: front, sway, ground, grain")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
