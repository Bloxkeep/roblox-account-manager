# Each picture's own foreground, built from the pieces in fore.py. Coordinates are the pictures' own (1600 × 1000).
#
#   python dev/scenes/fore_scenes.py NAME SCENE.svg
import re
import sys

from fore import (_mix, floating_rock, clear_thin, clear_blades, clear_shapes, clear_stalks, bench, bollards, clear, driftwood, fence, float_lanterns, gravestones, hedge, hydrangeas, iron_fence,
                  junk, lantern_string, leaf_piles, pier, put, rocks, rowboat, run, sandcastle, scene, stalagmites, tent)


@scene
def dalat(s, rng):
    s, n = clear(s, 700)
    sun = 480
    out = fence(rng, [(30, 742), (100, 772), (172, 810), (240, 856), (304, 905)], 58, "#2b3a30", "#6f8a72", sun)
    # Hydrangeas (Da Lat's flower), a little washed by the morning haze.
    flowers = [(_mix(d, "#c9ddd6", 0.22), _mix(l, "#c9ddd6", 0.22)) for d, l in
               (("#48679f", "#86a6de"), ("#6e58a0", "#a993d6"), ("#a9688f", "#e0a0c2"))]
    for x, y, w, h in ((58, 830, 150, 96), (196, 880, 130, 84), (300, 975, 120, 74), (92, 985, 190, 112),
                       (1545, 905, 120, 70), (1470, 985, 150, 80)):
        out += hydrangeas(rng, x, y, w, h, "#1d4a3e", "#3f7d66", flowers, sun)
    out += rowboat(1010, 905, 190, "#3d2c22", "#5d4433", "#9b7a58", facing=-1)
    return put(s, out), f"clumps out {n}"


@scene
def halong(s, rng):
    s, n = clear(s, 700)
    sun = 1120
    out = junk(560, 712, 95, "#5d625f", "#a07a6c", "#7d5d52", "#b9b2a4", facing=1, reflect=0.22)
    out += rocks(rng, [(235, 1000, 190, 90), (362, 1006, 110, 46)], "#3f6662", "#17302d", sun, "#10221f", water=0.3)
    out += junk(1180, 880, 250, "#3a2a24", "#8a3b2a", "#5e2519", "#9a7656", facing=-1)
    return put(s, out), f"clumps out {n}"


@scene
def hoian(s, rng):
    s, n = clear(s, 700)
    spots = [(360, 845, 15), (530, 905, 20), (705, 815, 12), (880, 935, 24), (1050, 860, 15), (1225, 960, 27),
             (1385, 880, 17), (600, 985, 30), (1480, 990, 32), (980, 780, 10)]
    out = float_lanterns(rng, spots, ["#e8503a", "#f2a03d", "#f6d36b"], "#ffb54a", "#2b2550")
    out += rowboat(170, 985, 330, "#17142a", "#272140", "#6a5a86", facing=1, oars=False, reflect=0.35)
    return put(s, out), f"clumps out {n}"


@scene
def halloween(s, rng):
    s, n = clear(s, 800)
    s, t = clear_thin(s, 820)
    n += t
    s, k = clear_stalks(s, 800)
    s, j = clear_blades(s, 800, ["#07020c", "#26112c"])
    n += k + j
    moon = 1055
    out = iron_fence([(1290, 952), (1440, 958), (1600, 962)], 48, "#0c0710")
    out += gravestones(rng, [(1330, 978, 40, 64), (1418, 990, 48, 78), (1520, 982, 42, 92), (560, 975, 38, 60),
                             (640, 990, 44, 70)], "#2c2236", "#7a6694", "#0d0812", moon)
    return put(s, out), f"clumps out {n}"


@scene
def savanna(s, rng):
    s, n = clear(s, 800)
    s, t = clear_thin(s, 790)
    n += t
    s, k = clear_stalks(s, 800)
    s, j = clear_blades(s, 800, ["#2e1622"])
    n += k + j
    sun = 960
    out = rocks(rng, [(150, 1000, 300, 130), (345, 1004, 160, 70), (1490, 1004, 230, 100), (1335, 1008, 110, 45)],
                "#b26a40", "#5a2f22", sun, "#3a1c14", alpha=0.5)
    return put(s, out), f"clumps out {n}"


@scene
def nightbeach(s, rng):
    s, n = clear(s, 750)
    s, t = clear_thin(s, 760)
    n += t
    s, j = clear_blades(s, 800, ["#0a1226"])
    n += j
    # Reed stubs drawn as thin bars.
    s, k = re.subn(r'<rect x="-?[\d.]+" y="(?:79\d|[89]\d\d)(?:\.\d+)?" width="[0-5](?:\.\d+)?" height="[\d.]+"[^>]*fill="#0a1226"[^>]*/>', "", s)
    n += k
    moon = 995
    out = driftwood(330, 975, 380, "#34314c", "#8582ad", "#07061a", moon, angle=-3)
    out += rocks(rng, [(1360, 996, 190, 80), (1490, 1004, 140, 55)], "#5a5a86", "#15142c", moon, "#07061a", alpha=0.6)
    return put(s, out), f"clumps out {n}"


@scene
def skylanterns(s, rng):
    s, n = clear(s, 750)
    s, t = clear_thin(s, 830)
    n += t
    s, k = clear_stalks(s, 800)
    n += k
    out = pier(-30, 985, 330, 830, 260, "#2d2444", "#7a6a9c", "#120e22")
    out += rowboat(600, 930, 240, "#1a1530", "#2a2246", "#7a6a9c", facing=-1, oars=False)
    return put(s, out), f"clumps out {n}"


@scene
def phongnha(s, rng):
    s, n = clear(s, 750)
    s, t = clear_thin(s, 800, xs=[(-40, 640), (1000, 1640)], wide=40)
    n += t
    # The fern mounds in the near corners: jagged closed outlines low at the sides.
    s, j = clear_shapes(s, lambda p: len(p) > 8 and min(y for _, y in p) > 820
                        and (max(x for x, _ in p) < 640 or min(x for x, _ in p) > 1000))
    n += j
    mouth = 800
    # Wet boulders at the water's edge in the near corners, lit from the cave mouth.
    out = rocks(rng, [(80, 1004, 260, 150), (250, 1010, 120, 60), (1520, 1004, 280, 170), (1350, 1010, 130, 56)],
                "#35594f", "#0f1d1a", mouth, "#050b0a", water=0.25)
    out += rowboat(920, 905, 250, "#0f1b1a", "#1d2e2a", "#86b3a2", facing=-1, reflect=0.35)
    return put(s, out), f"clumps out {n}"


@scene
def rainy(s, rng):
    s, n = clear(s, 800)
    out = bench(190, 985, 220, "#1c2733", "#0a1118", "#6f8aa3", "#03070b")
    out += bollards([1390, 1470, 1550], 992, 92, "#121b24", "#b48a3c")
    return put(s, out), f"clumps out {n}"


@scene
def school(s, rng):
    s, n = clear(s, 750)
    sun = 270
    out = hedge(30, 650, 990, 58, "#3f8a3a", "#7cc35a", "#245c26", sun)
    out += hedge(985, 1570, 990, 58, "#3f8a3a", "#7cc35a", "#245c26", sun)
    return put(s, out), f"clumps out {n}"


@scene
def desert(s, rng):
    s, n = clear(s, 800)
    sun = 450
    out = rocks(rng, [(300, 990, 170, 70), (420, 1004, 110, 40), (1390, 996, 170, 60)], "#d39373", "#7a4a46", sun,
                "#4a2a30", alpha=0.45)
    return put(s, out), f"clumps out {n}"


@scene
def autumn(s, rng):
    s, n = clear(s, 750)
    s, t = clear_thin(s, 830)
    n += t
    s, j = clear_blades(s, 860, ["#3a1219"])
    n += j
    sun = 480
    out = fence(rng, [(1180, 1004), (1262, 968), (1344, 940), (1426, 918), (1508, 900), (1590, 886)], 82,
                "#3f2219", "#c98a5a", sun)
    out += leaf_piles(rng, [(190, 990, 240), (430, 1000, 170), (1450, 996, 190)],
                      ["#6e2a1a", "#d9772e", "#e8a23a", "#b8452a", "#8a3a20"], "#2e140e")
    return put(s, out), f"clumps out {n}"


@scene
def summer(s, rng):
    s, n = clear(s, 800)
    s, t = clear_thin(s, 850, xs=[(1250, 1640), (-40, 400)])
    n += t
    sun = 1180
    out = sandcastle(260, 975, 150, "#e0c08a", "#f3dcaa", "#b8945e", "#e2463c", None, sun)
    out += rocks(rng, [(1300, 998, 150, 58)], "#9a9d96", "#4a4f50", sun, "#a8895a", alpha=0.45)
    return put(s, out), f"clumps out {n}"


@scene
def aurora(s, rng):
    s, n = clear(s, 800)
    sky = 800
    out = rocks(rng, [(250, 992, 130, 42), (900, 990, 170, 50), (1025, 999, 92, 30), (1250, 996, 120, 38)],
                "#35556a", "#0b161c", sky, "#02060a", alpha=0.7)
    out += tent(560, 975, 120, 72, "#c0552e", "#7a2f1c", "#ffb35a", "#02060a")
    return put(s, out), f"clumps out {n}"


@scene
def valentine(s, rng):
    s, n = clear(s, 800)
    s, t = clear_thin(s, 720, slim=20)
    n += t
    sun = 1015
    out = rowboat(1280, 950, 220, "#2a1430", "#3d2040", "#d88aa8", facing=-1)
    return put(s, out), f"clumps out {n}"



@scene
def skyislands(s, rng):
    # The dark mounds in the near corners with their grass and flowers: ground standing below a sea of cloud.
    s, n = clear(s, 780)
    s, k = clear_stalks(s, 780)
    n += k
    s, t = clear_thin(s, 780, xs=[(-60, 600), (1100, 1660)], slim=70)
    s, j = clear_shapes(s, lambda p: min(y for _, y in p) > 780 and max(y for _, y in p) >= 990
                        and (min(x for x, _ in p) < 0 or max(x for x, _ in p) > 1600))
    # What is left of the mounds' grass (blades wider than thin, past the frame), by their colour.
    s, k = re.subn(r'<path d="M[^"]*" fill="#16324a"[^>]*/>', "", s)
    # The lit rim along the right mound's top.
    s, r = re.subn(r'<path d="M1217\.1,978\.3 [^"]*"[^>]*stroke="#ffcfa0"[^>]*/>', "", s)
    k += r
    n += t + j + k
    sun = 310
    out = floating_rock(rng, 120, 868, 300, 170, "#8a7a68", "#a98f74", "#4f3f3a", sun)
    out += floating_rock(rng, 1470, 842, 120, 74, "#9a8a78", "#b39a80", "#5f4f48", sun)
    return put(s, out), f"cleared {n}"

if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2])
