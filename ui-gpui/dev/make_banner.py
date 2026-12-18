"""Pixel-art banners for the profile's banner themes (src/pages/deco/pixel.rs): 480x54, 8 frames that loop, drawn
with ink outlines, one small palette, shading and ordered dither. Each scene is drawn 256 wide and stands at the right
end; what lies left of it fills wide banners and the foot under the profile's picture. Writes banner-<name>.png (the 8
frames stacked, one picture pixel a pixel). Run from ui-gpui: python dev/make_banner.py assets/deco"""
import math
import os
import sys

from PIL import Image, ImageDraw

W, H, N = 256, 54, 8  # W changes while a frame is made: the scene at 256, then the whole banner

# The palette: every scene takes its colours from here.
INK = (22, 18, 36)
N0, N1, N2, N3 = (18, 20, 44), (30, 34, 70), (48, 52, 100), (76, 82, 140)
U0, U1, U2, U3 = (52, 32, 80), (88, 52, 120), (140, 84, 160), (200, 132, 188)
O0, O1, O2, O3, O4 = (112, 46, 52), (198, 88, 70), (240, 142, 80), (255, 200, 112), (255, 238, 176)
R1, R2 = (190, 52, 66), (236, 96, 98)
G0, G1, G2, G3 = (22, 52, 48), (36, 88, 64), (72, 138, 80), (142, 190, 102)
B1, B2, B3 = (44, 84, 140), (80, 132, 192), (146, 194, 232)
W0, W1, W2, W3 = (52, 34, 38), (94, 60, 50), (146, 96, 66), (196, 144, 98)
S0, S1, S2, S3 = (70, 72, 98), (122, 126, 152), (188, 192, 212), (238, 240, 248)

BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]


def bayer(x, y):
    return (BAYER[int(y) % 4][int(x) % 4] + 0.5) / 16


def wave(f, amp=1.0, phase=0.0):
    """A value that goes round once in the 8 frames, so the loop has no seam."""
    return amp * math.sin(2 * math.pi * f / N + phase)


class Cv:
    def __init__(self):
        self.im = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        self.p = self.im.load()

    def px(self, x, y, col):
        x, y = int(math.floor(x + 0.5)), int(math.floor(y + 0.5))
        if 0 <= x < W and 0 <= y < H:
            self.p[x, y] = col + (255,)

    def rect(self, x, y, w, h, col):
        for j in range(int(y), int(y + h)):
            for i in range(int(x), int(x + w)):
                self.px(i, j, col)

    def ellipse(self, cx, cy, rx, ry, col):
        for j in range(int(cy - ry) - 1, int(cy + ry) + 2):
            for i in range(int(cx - rx) - 1, int(cx + rx) + 2):
                if ((i - cx) / max(rx, 0.5)) ** 2 + ((j - cy) / max(ry, 0.5)) ** 2 <= 1.0:
                    self.px(i, j, col)

    def poly(self, pts, col):
        ImageDraw.Draw(self.im).polygon([(round(x), round(y)) for x, y in pts], fill=col + (255,))

    def line(self, x0, y0, x1, y1, col):
        n = int(max(abs(x1 - x0), abs(y1 - y0))) or 1
        for k in range(n + 1):
            self.px(x0 + (x1 - x0) * k / n, y0 + (y1 - y0) * k / n, col)

    def grad(self, x, y, w, h, stops):
        """Bands of `stops` from top to bottom, each step dithered into the next."""
        for j in range(int(y), int(y + h)):
            t = (j - y) / max(h - 1, 1) * (len(stops) - 1)
            i = min(int(t), len(stops) - 2)
            fr = t - i
            for k in range(int(x), int(x + w)):
                self.px(k, j, stops[i + 1] if fr > bayer(k, j) else stops[i])

    def shade(self, col, dens):
        """`col` over the drawn pixels where dens(x, y) beats the dither threshold: shadows and light."""
        for j in range(H):
            for i in range(W):
                if self.p[i, j][3] and dens(i, j) > bayer(i, j):
                    self.p[i, j] = col + (255,)

    def glow(self, cx, cy, r, col, strength=0.5):
        """A dithered round light over what is drawn."""
        for j in range(int(cy - r), int(cy + r) + 1):
            for i in range(int(cx - r), int(cx + r) + 1):
                d = math.hypot(i - cx, j - cy) / r
                if d < 1 and 0 <= i < W and 0 <= j < H and self.p[i, j][3] and strength * (1 - d) ** 1.5 > bayer(i, j):
                    self.p[i, j] = col + (255,)

    def stamp(self, layer, ink=True):
        """`layer` laid over this, with an ink line round what it holds."""
        lp = layer.p
        if ink:
            for j in range(H):
                for i in range(W):
                    if lp[i, j][3]:
                        continue
                    for di, dj in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                        if 0 <= i + di < W and 0 <= j + dj < H and lp[i + di, j + dj][3]:
                            self.p[i, j] = INK + (255,)
                            break
        for j in range(H):
            for i in range(W):
                if lp[i, j][3]:
                    self.p[i, j] = lp[i, j]


def layer(draw):
    lay = Cv()
    draw(lay)
    return lay





FULL = 480  # the banner picture's width; the 256 wide scene stands at its right end

# ── Rain on a wide window at night, a cat asleep on the sill ──
RAIN = [((i * 53) % 150 + 96, (i * 23) % 64) for i in range(70)]
TOWERS = [(100, 22, 7), (108, 15, 6), (115, 25, 5), (121, 11, 7), (129, 20, 6), (136, 13, 8), (145, 23, 6), (152, 17, 7),
          (160, 9, 6), (167, 21, 8), (176, 14, 6), (183, 24, 5), (189, 12, 7), (197, 19, 6)]

def rainy_window_cat(c, f):
    c.grad(0, 0, W, 46, [U0, W0, W0])
    c.grad(0, 46, W, 8, [W1, W0])
    for x in range(0, W, 12):
        c.line(x, 46, x, 53, W0)
    c.glow(236, 14, 34, W1, 0.9)
    c.glow(236, 14, 18, O0, 0.7)
    c.glow(52, 20, 20, W1, 0.5)

    # A small framed picture and a shelf with books on the wall at the left.
    def wall(l):
        l.rect(40, 8, 22, 15, W2)
        l.shade(W3, lambda x, y: 0.9 if y == 8 or x == 40 else 0)
        l.rect(70, 22, 22, 2, W2)
        l.shade(W3, lambda x, y: 1 if y == 22 and x >= 70 else 0)
    c.stamp(layer(wall))
    c.grad(42, 10, 18, 11, [U1, R1, O2])
    for i, (x, h, col) in enumerate(((73, 8, R1), (76, 9, B1), (79, 7, G1), (82, 10, O1), (86, 8, U2))):
        c.rect(x, 22 - h, 3, h, col)
        c.px(x, 22 - h, INK)

    gx, gy, gw, gh = 98, 7, 104, 31
    c.grad(gx, gy, gw, gh, [N0, N1, U1])
    for k, (x, top, wid) in enumerate(TOWERS):
        c.rect(x, gy + top, wid, gh - top, N2 if k % 2 else U0)
        for j in range(gy + top + 2, gy + gh - 1, 3):
            for i in range(x + 1, x + wid - 1, 2):
                lit = (i * 7 + j * 3 + k) % 5
                if lit == 0 or (lit == 1 and (f + i) % 8 < 5):
                    c.px(i, j, O3 if (i + j) % 3 else O4)
    for x0, y0 in RAIN:
        y = (y0 + f * 8) % 64 - 6
        for k in range(4):
            x, yy = x0 - (y + k) / 3, y + k
            if gx <= x < gx + gw and gy <= yy < gy + gh:
                c.px(x, yy, B3 if k < 2 else B2)
    for x, y in ((103, 12), (127, 18), (138, 29), (109, 31), (118, 10), (158, 14), (171, 30), (190, 20)):
        c.px(x, y, S2)

    def frame(l):
        l.rect(gx - 3, gy - 3, gw + 6, 3, W2)
        l.rect(gx - 3, gy + gh, gw + 6, 1, W2)
        l.rect(gx - 3, gy - 3, 3, gh + 4, W2)
        l.rect(gx + gw, gy - 3, 3, gh + 4, W2)
        for m in (gx + gw // 3, gx + 2 * gw // 3):
            l.rect(m - 1, gy, 2, gh, W2)
        l.rect(gx, gy + gh // 2 - 1, gw, 2, W2)
        l.shade(W3, lambda x, y: 0.9 if (y == gy - 3 or x == gx - 3) else 0)
        l.shade(W1, lambda x, y: 0.6 if (x >= gx + gw or y >= gy + gh) else 0)
    c.stamp(layer(frame))

    def sill(l):
        l.rect(gx - 8, 38, gw + 16, 5, W2)
        l.shade(W3, lambda x, y: 1 if y == 38 else 0)
        l.shade(W1, lambda x, y: 0.7 if y >= 41 else 0)
    c.stamp(layer(sill))

    breath = 1 if f in (2, 3, 4) else 0
    flick = {5: 2, 6: 3, 7: 1}.get(f, 0)
    cx = 148

    def cat(l):
        l.ellipse(cx, 34.5 - breath * 0.5, 12, 3.6 + breath * 0.5, O2)
        l.ellipse(cx - 12, 34.5, 5, 3.6, O2)
        l.poly([(cx - 16, 32), (cx - 15, 28), (cx - 12.5, 31)], O2)
        l.poly([(cx - 11, 31), (cx - 9, 28), (cx - 8, 32)], O2)
        for i in range(19):
            x = cx + 11 - i
            y = 37.5 - (flick * (i - 13) / 5 if i > 13 else 0)
            l.rect(x, y, 1, 2, O2)
        l.shade(O1, lambda x, y: 0.95 if (x - cx) in (-6, -5, -1, 0, 4, 5) and y < 36 else 0)
        l.shade(O3, lambda x, y: 0.8 if y <= 32 - breath else 0)
        l.shade(O1, lambda x, y: 0.6 if y >= 37 else 0)
    c.stamp(layer(cat))
    for x in (cx - 14, cx - 11):
        c.px(x, 35, INK)
        c.px(x + 1, 35, INK)
    c.px(cx - 15, 30, R2)
    c.px(cx - 10, 30, R2)

    ux = 180
    def cup(l):
        l.rect(ux, 33, 6, 5, S3)
        l.rect(ux + 6, 34, 2, 2, S3)
        l.shade(S2, lambda x, y: 0.7 if x >= ux + 4 else 0)
    c.stamp(layer(cup))
    c.rect(ux + 1, 33, 4, 1, O0)
    for s, x0 in enumerate((ux + 2, ux + 4)):
        for y in range(22, 32):
            k = 32 - y
            x = x0 + math.sin(y * 0.7 + f * math.pi / 4 + s * 2) * 1.2
            if (1 - k / 11) > bayer(x, y) + 0.15:
                c.px(x, y, S2)

    px0 = 222
    def plant(l):
        for k, (dx, top, lean) in enumerate(((0, 30, -4), (3, 27, 0), (6, 31, 4), (2, 34, -6), (5, 34, 6))):
            l.ellipse(px0 + dx + lean * 0.6 + wave(f, 1, k), top + 4, 2.4, 4.5, G2)
        l.shade(G1, lambda x, y: 0.6 if x >= px0 + 4 else 0.2)
        l.poly([(px0 - 4, 42), (px0 + 10, 42), (px0 + 8, 52), (px0 - 2, 52)], O1)
        l.shade(O0, lambda x, y: 0.7 if x >= px0 + 5 and y >= 42 else 0)
        l.shade(O2, lambda x, y: 1 if y == 42 else 0)
    c.stamp(layer(plant))

    lx = 240
    c.line(lx, 0, lx, 7, INK)
    def lamp(l):
        l.poly([(lx - 5, 8), (lx + 5, 8), (lx + 8, 14), (lx - 8, 14)], O2)
        l.shade(O3, lambda x, y: 0.7 if x < lx else 0.2)
        l.shade(O1, lambda x, y: 0.6 if x > lx + 4 else 0)
    c.stamp(layer(lamp))
    c.rect(lx - 3, 15, 6, 1, O4)


# ── A lighthouse on a cliff at sunset, the open sea to the left ──
SUN_X, HORIZON = 120, 33

def lighthouse_dusk(c, f):
    c.grad(0, 0, W, HORIZON, [U1, U2, R2, O2, O3])
    for j in range(HORIZON - 9, HORIZON):
        for i in range(SUN_X - 10, SUN_X + 11):
            d = math.hypot(i - SUN_X, j - HORIZON)
            if d <= 9:
                c.px(i, j, O4 if d < 7 else O3)
    drift = round(wave(f, 1.5))

    def clouds(l):
        for cx, cy, w in ((20, 7, 9), (34, 5, 7), (70, 10, 10), (84, 8, 7), (104, 11, 9), (140, 6, 8), (150, 9, 10),
                          (176, 4, 6), (196, 11, 9)):
            l.ellipse(cx + drift, cy, w, 2.6, U3)
        l.shade(O3, lambda x, y: 0.75 if (y >= 9 and abs(x - SUN_X) < 60) or y >= 12 else 0)
        l.shade(U2, lambda x, y: 0.5 if y <= 5 else 0)
    c.stamp(layer(clouds), ink=False)

    c.grad(0, HORIZON, W, H - HORIZON, [U2, U1, N2, N1])
    for j in range(HORIZON, H):
        spread = 3 + (j - HORIZON) * 0.55
        for i in range(int(SUN_X - spread), int(SUN_X + spread) + 1):
            if (j - HORIZON) % 2 == 0 and (i + j * 3 + f * 2) % 6 < 3:
                c.px(i, j, O4 if (j - HORIZON) < 6 else O3)
    for j in range(HORIZON + 2, H, 3):
        step = 1 if (j // 3) % 2 else -1
        for i in range(W):
            if (i + f * 2 * step) % 16 < 3 and abs(i - SUN_X) > 4 + (j - HORIZON) * 0.55:
                c.px(i, j, U3 if j < 42 else N3)

    lx, ly = 192, 7
    ang = math.radians(180 + (9, 12, 15, 18, 21, 18, 15, 12)[f])
    half = math.radians(4.5)
    for j in range(H):
        for i in range(0, lx):
            dx, dy = i - lx, j - ly
            d = math.hypot(dx, dy)
            a = math.atan2(dy, dx) % (2 * math.pi)
            off = abs((a - ang + math.pi) % (2 * math.pi) - math.pi)
            if d <= 3 or off >= half:
                continue
            if off < math.radians(1.3) and d < 70:
                c.px(i, j, O4)
            elif 0.95 * (1 - d / 120) * (1 - off / half) > bayer(i, j):
                c.px(i, j, O4 if d < 50 else O3)

    X = 112  # the cliff and tower drawn as in the 96 wide scene, moved right (clear of the banner's buttons)
    def cliff(l):
        l.poly([(X + 58, 54), (X + 62, 42), (X + 68, 35), (X + 78, 32), (W, 31), (W, 54)], S0)
        l.shade(N2, lambda x, y: 0.75 if x < X + 72 or y > 46 else 0.2)
        for y0, x0 in ((38, X + 66), (44, X + 62), (49, X + 60)):
            for i in range(x0, W):
                yy = y0 + (i * 3 % 7) // 3
                if l.p[min(i, W - 1), min(yy, H - 1)][3]:
                    l.px(i, yy, N2)
                    l.px(i, yy - 1, S1 if (i // 3) % 2 else S0)
        l.poly([(X + 66, 36), (X + 68, 34), (X + 78, 31), (W, 30), (W, 33), (X + 78, 34)], G1)
        l.shade(G2, lambda x, y: 0.7 if y <= 31 else 0)
    c.stamp(layer(cliff))

    def band(y):
        return 15 <= y <= 18 or 23 <= y <= 26

    def tower(l):
        l.poly([(X + 76, 31), (X + 84, 31), (X + 83, 12), (X + 77, 12)], S3)
        for top in (15, 23):
            l.rect(X + 76, top, 9, 4, R1)
        l.shade(S2, lambda x, y: 0.7 if x >= X + 81 and y > 12 and not band(y) else 0)
        l.shade(O0, lambda x, y: 0.6 if x >= X + 82 and band(y) else 0)
        l.rect(X + 75, 10, 11, 2, S1)
        l.rect(X + 77, 5, 7, 5, O4)
        l.poly([(X + 76, 5), (X + 80, 1), (X + 84, 5)], R1)
        l.rect(X + 79, 27, 2, 4, W1)
    t = layer(tower)
    for y in range(12, 31):
        wdt = 3 + (y - 12) / 19 * 1
        for i in range(W):
            if t.p[i, y][3] and abs(i + 0.5 - (X + 80)) > wdt + 0.6:
                t.p[i, y] = (0, 0, 0, 0)
    c.stamp(t)
    c.line(X + 80, 5, X + 80, 9, INK)

    bob = round(wave(f, 1))
    B = 118
    def boat(l):
        l.poly([(B + 14, 42 + bob), (B + 30, 42 + bob), (B + 27, 45 + bob), (B + 17, 45 + bob)], W1)
        l.poly([(B + 22, 41 + bob), (B + 22, 30 + bob), (B + 28, 41 + bob)], S3)
        l.poly([(B + 21, 41 + bob), (B + 21, 33 + bob), (B + 16, 41 + bob)], S2)
        l.shade(W2, lambda x, y: 1 if y == 42 + bob else 0)
    c.stamp(layer(boat))
    c.line(B + 21.5, 29 + bob, B + 21.5, 41 + bob, INK)
    for i in range(B + 16, B + 29, 2):
        c.px(i, 46 + bob, N1)

    # Gulls: across the whole width in the 8 frames (32 px a frame), so the loop closes on itself.
    for k, (x0, y0) in enumerate(((40, 15), (150, 20), (95, 12))):
        x, y = (x0 + f * 32) % W, y0 + (f % 2)
        up = (f + k) % 2 == 0
        c.px(x, y, INK)
        for d in (1, 2):
            dy = (-1 if d == 1 else -2) if up else (0 if d == 1 else 1)
            c.px(x - d, y + dy, INK)
            c.px(x + d, y + dy, INK)



# ── What fills the banner left of the scene (under the profile's picture on narrow screens) ──

def rain_left(c, f):
    c.grad(0, 0, 224, 46, [U0, W0, W0])
    c.grad(0, 46, 224, 8, [W1, W0])
    for x in range(0, 224, 12):
        c.line(x, 46, x, 53, W0)
    # A string of lights along the top, each one twinkling on its own beat.
    for i in range(0, 224, 2):
        y = 3 + 3 * math.sin(math.pi * (i % 56) / 56)
        c.px(i, y, W1)
    for k, i in enumerate(range(6, 224, 14)):
        y = 3 + 3 * math.sin(math.pi * (i % 56) / 56) + 1
        on = (k * 3 + f) % 8 < 5
        col = (O4, R2, B3, G3)[k % 4] if on else (O1, R1, B1, G1)[k % 4]
        c.px(i, y, col); c.px(i, y + 1, col)
        if on:
            c.glow(i, y + 1, 4, (O3, R2, B2, G2)[k % 4], 0.35)

    # A tall bookcase.
    def case(l):
        l.rect(120, 12, 40, 34, W1)
        l.shade(W2, lambda x, y: 1 if x in (120, 121) or y == 12 else 0)
    c.stamp(layer(case))
    cols = (R1, B1, G1, O1, U2, S1, R2, B2)
    for row, y in enumerate((14, 25, 36)):
        c.rect(122, y + 9, 36, 1, W0)
        x = 123
        k = row * 3
        while x < 156:
            h = 6 + (k * 5) % 3
            wd = 2 + (k % 2)
            c.rect(x, y + 9 - h, wd, h, cols[k % len(cols)])
            c.px(x, y + 9 - h, INK)
            x += wd + (1 if k % 4 == 3 else 0)
            k += 1
    # A poster and a guitar against the wall.
    def poster(l):
        l.rect(50, 10, 26, 18, S2)
    c.stamp(layer(poster))
    c.grad(52, 12, 22, 14, [B1, U2, R2])
    c.ellipse(63, 20, 4, 4, O3)
    def guitar(l):
        l.rect(94, 14, 2, 18, W1)
        l.ellipse(95, 36, 6, 6, O1)
        l.ellipse(95, 30, 4, 4, O1)
        l.shade(O2, lambda x, y: 0.7 if x < 94 else 0)
    c.stamp(layer(guitar))
    c.ellipse(95, 34, 1.5, 1.5, INK)
    # A small rug.
    c.rect(20, 49, 70, 3, R1)
    for x in range(20, 90, 4):
        c.px(x, 50, O2)


def sea_left(c, f):
    c.grad(0, 0, 224, HORIZON, [U1, U2, R2, O2, O3])
    drift = round(wave(f, 1.5))

    def clouds(l):
        for cx, cy, w in ((24, 9, 10), (40, 7, 7), (96, 5, 8), (150, 10, 9), (170, 8, 7), (206, 4, 6)):
            l.ellipse(cx + drift, cy, w, 2.6, U3)
        l.shade(O3, lambda x, y: 0.75 if y >= 9 else 0)
        l.shade(U2, lambda x, y: 0.5 if y <= 5 else 0)
    c.stamp(layer(clouds), ink=False)
    c.grad(0, HORIZON, 224, H - HORIZON, [U2, U1, N2, N1])
    for j in range(HORIZON + 2, H, 3):
        step = 1 if (j // 3) % 2 else -1
        for i in range(224):
            if (i + f * 2 * step) % 16 < 3:
                c.px(i, j, U3 if j < 42 else N3)

    # A far island with two palms on the horizon.
    def isle(l):
        l.ellipse(70, HORIZON + 1, 26, 4, U0)
    c.stamp(layer(isle), ink=False)
    c.rect(44, HORIZON, 52, 2, U2)
    for x0, lean in ((62, -1), (76, 1)):
        for k in range(8):
            c.px(x0 + lean * k / 4, HORIZON - 2 - k, U0)
        top = (x0 + lean * 2, HORIZON - 10)
        sway = wave(f, 1, x0)
        for dx, dy in ((-4, 1), (-2, -1), (2, -1), (4, 1), (-3, 2), (3, 2)):
            c.line(top[0], top[1], top[0] + dx + sway * 0.5, top[1] + dy, U0)
    # A gull far off.
    x, y = (30 + f * 28) % 224, 18 + (f % 2)
    up = f % 2 == 0
    c.px(x, y, INK)
    for d in (1, 2):
        dy = (-1 if d == 1 else -2) if up else (0 if d == 1 else 1)
        c.px(x - d, y + dy, INK); c.px(x + d, y + dy, INK)


SCENES = {"rain": (rainy_window_cat, rain_left), "lighthouse": (lighthouse_dusk, sea_left)}


def frame_of(draw, left, f):
    global W
    W = 256
    c = Cv(); draw(c, f)
    W = FULL
    big = Cv(); left(big, f)
    big.im.paste(c.im, (FULL - 256, 0))
    return big.im


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "."
    for name, (draw, left) in SCENES.items():
        frames = [frame_of(draw, left, f) for f in range(N)]
        sheet = Image.new("RGB", (FULL, H * N))
        for f, fr in enumerate(frames):
            sheet.paste(fr.convert("RGB"), (0, f * H))
        sheet.save(os.path.join(out, f"banner-{name}.png"), optimize=True)
        print(name, sheet.size)


if __name__ == "__main__":
    main()
