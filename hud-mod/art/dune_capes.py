"""Draws the Dune collab capes. Run: python3 dune_capes.py <capes folder> [preview folder]

For each cape:
  <id>.png        normal 64x32 cape layout (x16): a still of the cape, its lining and the elytra
  <id>_base.png   the cloth (lit by the world)
  <id>_glow.png   animated light, a sheet of frames (always bright), loops without a seam
  <id>_glow_small.png  the same sheet in small, for menus and far away players
"""
import sys, os, math, json
import numpy as np, cv2

OUT = sys.argv[1] if len(sys.argv) > 1 else '.'
PREV = sys.argv[2] if len(sys.argv) > 2 else None
W, H, S = 160, 256, 4            # one frame, and how much bigger shapes are drawn
COLS = 8
TAU = math.pi * 2

def rgb(h): return np.array([int(h[i:i + 2], 16) for i in (1, 3, 5)], np.float32) / 255
def blur(a, s): return cv2.GaussianBlur(a, (0, 0), s, borderType=cv2.BORDER_REPLICATE)
def glowblur(a, s): return cv2.GaussianBlur(a, (0, 0), s, borderType=cv2.BORDER_CONSTANT)
def down(a): return cv2.resize(a, (W, H), interpolation=cv2.INTER_AREA)
def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t)
def mix(a, b, t): return a * (1 - t) + b * t

yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
U, V = (xx + .5) / W, (yy + .5) / H

def noise(seed, cells):
    """Soft cloud noise, 0..1."""
    r = np.random.default_rng(seed); out = np.zeros((H, W), np.float32); amp = 1; tot = 0
    for k in range(4):
        n = cells * 2 ** k
        g = r.random((int(n * 1.6) + 2, n + 2)).astype(np.float32)
        out += amp * cv2.resize(g, (W, H), interpolation=cv2.INTER_CUBIC); tot += amp; amp *= .5
    return np.clip(out / tot, 0, 1)

def fabric(img, seed):
    """Fine weave and soft folds, so it reads as cloth."""
    weave = 1 + .035 * np.sin(xx * math.pi) * np.sin(yy * math.pi / 1.0 + .5)
    grain = 1 + .05 * (np.random.default_rng(seed).random((H, W)).astype(np.float32) - .5)
    folds = 1 + .10 * np.sin(U * 15 + 1.2 * np.sin(V * 2.4)) * smooth(0, .8, V) + .05 * np.sin(U * 31 + V * 3)
    return img * (weave * grain * folds)[..., None]

def border_dist(): return np.minimum(np.minimum(xx, W - 1 - xx), np.minimum(yy, H - 1 - yy))

def emit(light):
    """Light to a straight-alpha picture: looks added on when blended over dark cloth."""
    light = light + np.maximum(light.max(-1, keepdims=True) - 1, 0) * np.array([.75, .62, .8], np.float32)  # too bright turns white-hot
    a = np.clip(light.max(-1), 0, 1)
    c = light / np.maximum(light.max(-1, keepdims=True), 1e-4)
    return np.dstack([c, a])

def over(base, g): return base * (1 - g[..., 3:]) + g[..., :3] * g[..., 3:]
def u8(a): return (np.clip(a, 0, 1) * 255 + .5).astype(np.uint8)
def save(name, a, blur_tex=True):
    a = u8(a)
    cv2.imwrite(f'{OUT}/{name}.png', cv2.cvtColor(a, cv2.COLOR_RGBA2BGRA if a.shape[2] == 4 else cv2.COLOR_RGB2BGR), [cv2.IMWRITE_PNG_COMPRESSION, 9])
    if blur_tex: json.dump({"texture": {"blur": True, "clamp": True}}, open(f'{OUT}/{name}.png.mcmeta', 'w'))

def sheet(frames):
    h, w, c = frames[0].shape; rows = -(-len(frames) // COLS)
    out = np.zeros((rows * h, COLS * w, c), np.float32)
    for i, f in enumerate(frames): out[i // COLS * h:i // COLS * h + h, i % COLS * w:i % COLS * w + w] = f
    return out

# Elytra colours: dark, light, feather line, feather glow (a collab script can change them).
ELYTRA = ['#16062e', '#4a17a0', '#c99bff', '#8a35ff']

def publish(cid, base, glows, still, lining, trim):
    """Writes the four files."""
    save(cid + '_base', base)
    def lean(a):
        """Brightness lives in the alpha, so rounding the colour a little saves megabytes unseen."""
        q = np.round(a[..., :3] * 31) / 31 * (a[..., 3:] > 1 / 510)
        return np.dstack([q, a[..., 3]])
    def small(g):
        m = cv2.resize(g[..., :3] * g[..., 3:], (40, 64), interpolation=cv2.INTER_AREA)
        return emit(m)
    save(cid + '_glow', lean(sheet(glows)))
    save(cid + '_glow_small', lean(sheet([small(g) for g in glows])))
    done = [over(base, g) for g in glows]
    K = 16; im = np.zeros((32 * K, 64 * K, 4), np.float32)
    def put(x, y, w, h, pic):
        im[y * K:(y + h) * K, x * K:(x + w) * K, :3] = cv2.resize(pic, (w * K, h * K), interpolation=cv2.INTER_AREA)
        im[y * K:(y + h) * K, x * K:(x + w) * K, 3] = 1
    put(0, 0, 22, 17, np.ones((4, 4, 3), np.float32) * trim)
    put(1, 1, 10, 16, done[still]); put(12, 1, 10, 16, lining)
    # Elytra (22,0): the cape's cloth with glowing feather lines.
    ew, eh = 24 * K, 22 * K
    ey, ex = np.mgrid[0:eh, 0:ew].astype(np.float32)
    cloth = cv2.resize(base, (ew, eh), interpolation=cv2.INTER_LINEAR)
    cloth = mix(rgb(ELYTRA[0]), rgb(ELYTRA[1]), smooth(0, 1, ey / eh)[..., None]) * .75 + cv2.resize(lining, (ew, eh)) * .35
    for half in (0, 1):
        px = (ex - (2 + 10 * half) * K); ang = (px * (1 if half == 0 else 1)) / K
        line = np.exp(-((np.mod(ang + (ey / K) * .28, 2.5) - 1.25) / .10) ** 2) * ((px >= 0) & (px < 10 * K)) * smooth(0, 8, ey / K)
        halo = np.exp(-((np.mod(ang + (ey / K) * .28, 2.5) - 1.25) / .45) ** 2) * ((px >= 0) & (px < 10 * K)) * smooth(0, 10, ey / K)
        cloth = cloth + line[..., None] * rgb(ELYTRA[2]) * .9 + halo[..., None] * rgb(ELYTRA[3]) * .35
    im[0:eh, 22 * K:46 * K, :3] = np.clip(cloth, 0, 1)
    im[0:eh, 22 * K:46 * K, 3] = 1
    save(cid, im)
    if PREV:
        pick = [int(i * len(done) / 12) for i in range(12)]
        cv2.imwrite(f'{PREV}/{cid}.png', cv2.cvtColor(np.vstack([np.hstack([u8(done[i]) for i in pick[:6]]), np.hstack([u8(done[i]) for i in pick[6:]])]), cv2.COLOR_RGB2BGR))
        for i, d in enumerate(done): cv2.imwrite(f'{PREV}/{cid}_{i:02d}.png', cv2.cvtColor(u8(d), cv2.COLOR_RGB2BGR))

def lining_of(seed):
    l = mix(rgb('#1c0838'), rgb('#0d0320'), V[..., None]) * (0.85 + .35 * noise(seed, 4))[..., None]
    return fabric(np.broadcast_to(l, (H, W, 3)).copy(), seed)

def motes(i, n, seed, count):
    """Sparks drifting up; each one finishes a whole trip per loop, so it never jumps."""
    r = np.random.default_rng(seed); a = np.zeros((H * 2, W * 2), np.float32); t = i / n
    for _ in range(count):
        x0, ph, sw, sz, sp = r.random(), r.random(), r.uniform(2, 7), r.uniform(.5, 1.25), int(r.integers(1, 3))
        p = (t * sp + ph) % 1
        x = (x0 * .9 + .05) * W + sw * math.sin(TAU * (p + ph)); y = H * (1.03 - 1.06 * p)
        tw = math.sin(math.pi * p) * (.6 + .4 * math.sin(TAU * (3 * t + ph)))
        cv2.circle(a, (int(x * 32), int(y * 32)), int(sz * 32), float(max(tw, 0)), -1, cv2.LINE_AA, 4)
    a = cv2.resize(a, (W, H), interpolation=cv2.INTER_AREA)
    return a + 1.6 * glowblur(a, 2.2)

# ---------------------------------------------------------------- 1. Dune: the breathing D

def bez(p0, p1, p2, p3, n=40):
    t = np.linspace(0, 1, n)[:, None]; p0, p1, p2, p3 = map(np.array, (p0, p1, p2, p3))
    return (1 - t) ** 3 * p0 + 3 * (1 - t) ** 2 * t * p1 + 3 * (1 - t) * t * t * p2 + t ** 3 * p3

def fillpoly(polys):
    m = np.zeros((H * S, W * S), np.uint8)
    for pts, v in polys: cv2.fillPoly(m, [np.round(np.array(pts) * S * 16).astype(np.int32)], v, cv2.LINE_AA, 4)
    return m.astype(np.float32) / 255

def dune_d():
    outer = np.vstack([[[20, 56], [44, 67]], bez((44, 67), (112, 58), (140, 92), (138, 128)), bez((138, 128), (140, 164), (112, 198), (44, 189)), [[20, 200], [36, 172], [36, 84]]])
    inner = np.vstack([[[62, 92]], bez((62, 90), (98, 88), (112, 104), (111, 128)), bez((111, 128), (112, 152), (98, 168), (62, 166)), [[62, 164]]])
    big = fillpoly([(outer, 255), (inner, 0)])
    # a dune ridge sweeps through the letter
    t = np.linspace(0, 1, 60); cx = 14 + t * 132
    ridge = lambda o: 148 - 34 * np.sin(t * math.pi * .95 + .15) * (0.45 + t * .55) + 22 * (1 - t) + o
    wid = 2.1 * np.sin(math.pi * t) ** .5 + .05
    cut = fillpoly([(np.vstack([np.c_[cx, ridge(0) - wid], np.c_[cx, ridge(0) + wid][::-1]]), 255)])
    letter = np.clip(big - cut, 0, 1)
    dist = cv2.distanceTransform((letter > .5).astype(np.uint8), cv2.DIST_L2, 5) / S
    letter_s = down(letter); D = down(dist)
    gx, gy = cv2.Sobel(blur(dist, 3), cv2.CV_32F, 1, 0) , cv2.Sobel(blur(dist, 3), cv2.CV_32F, 0, 1)
    bevel = down(np.where(dist < 4.2, np.clip(-(gx * .5 + gy * .85) * S / 8, -1, 1), 0))

    # cloth: deep violet with flowing dune lines
    base = mix(rgb('#2a0c5c'), rgb('#12042c'), smooth(0, 1, np.hypot((U - .5) * 1.1, V - .5) * 1.5)[..., None])
    base = base + (noise(5, 3) - .5)[..., None] * rgb('#5a24b0') * .30
    lines = np.zeros((H, W), np.float32)
    for k in range(15):
        c = -.06 + k * .082 + .045 * np.sin(U * (3.2 + .25 * k) + k * .9) + .018 * np.sin(U * 9 + k * 2.1)
        d = (V - c) * H
        lines += .55 * np.exp(-(d / .75) ** 2) + .30 * np.exp(-np.maximum(d, 0) / 6) * (d > 0)
    base = base + (lines * .34)[..., None] * rgb('#6f32cf')
    base = base * (1 - .62 * blur(letter_s, 5))[..., None]          # the letter's shadow on the cloth
    b = border_dist()
    trim = np.exp(-((b - 5.5) / .8) ** 2) + .55 * np.exp(-((b - 9) / .5) ** 2)
    corner = np.exp(-((np.abs(np.minimum(xx, W - 1 - xx) - 7) + np.abs(np.minimum(yy, H - 1 - yy) - 7)) / 3.2) ** 4)
    base = base + (trim + corner)[..., None] * rgb('#8d4ff0') * .75
    base = fabric(np.clip(base, 0, 1), 1)
    # the metal body of the letter
    metal = mix(rgb('#b67bff'), rgb('#4c16ab'), smooth(60, 196, yy)[..., None])
    metal = metal * (1 + .06 * np.sin(yy * .55 + xx * .2))[..., None] + bevel[..., None] * np.array([.34, .28, .36], np.float32)
    base = mix(base, np.clip(metal, 0, 1), letter_s[..., None])

    edge = np.exp(-((D - 1.0) / .9) ** 2) * letter_s
    core = np.exp(-((D - 7.5) / 2.6) ** 2) * letter_s
    h1, h2, h3 = glowblur(letter_s, 3), glowblur(letter_s, 9), glowblur(letter_s, 24)
    cut_s = down(np.clip(cut * big, 0, 1)); cutg = cut_s + glowblur(cut_s, 3) * 1.3
    out = (1 - letter_s)
    N = 64; glows = []
    for i in range(N):
        t = i / N
        br = .14 + .86 * (.5 - .5 * math.cos(TAU * t)) ** 1.25                  # in and out, like breathing
        sweep = np.exp(-(((xx * .45 + yy) - (-60 + 420 * ((t + .5) % 1))) / 15) ** 2) * letter_s
        ripple = np.exp(-(((np.hypot(xx - 80, (yy - 128) * .85)) - (50 + 150 * t)) / 9) ** 2) * math.sin(math.pi * t) * lines
        L = (out * (h1 * (.22 + .55 * br)))[..., None] * rgb('#c07bff') \
          + (out * (h2 * (.16 + .72 * br)))[..., None] * rgb('#9238ff') \
          + (out * (h3 * (.08 + .62 * br)))[..., None] * rgb('#6a1cf0') \
          + (edge * (.40 + .60 * br))[..., None] * rgb('#ead2ff') \
          + (core * (.12 + .88 * br))[..., None] * rgb('#e2b8ff') \
          + (letter_s * (.05 + .28 * br))[..., None] * rgb('#a050ff') \
          + (cutg * (.35 + .65 * br))[..., None] * rgb('#f3e4ff') \
          + (sweep * .55)[..., None] * rgb('#ffffff') \
          + (ripple * .55)[..., None] * rgb('#b06aff') \
          + ((trim + corner) * (.12 + .50 * br))[..., None] * rgb('#b472ff') \
          + (motes(i, N, 11, 26) * .9)[..., None] * rgb('#d9adff')
        glows.append(emit(L))
    publish('dune_d', base, glows, N // 2, lining_of(21), rgb('#3a1380'))

# ---------------------------------------------------------------- 2. Dune: lightning that strikes a 7

def jag(pts, amp, rng, depth):
    """Midpoint displacement: turns straight lines into a lightning path."""
    pts = [np.array(p, np.float32) for p in pts]
    for _ in range(depth):
        new = [pts[0]]
        for a, b in zip(pts, pts[1:]):
            d = b - a; n = np.array([-d[1], d[0]]) / (np.hypot(*d) + 1e-6)
            new += [(a + b) / 2 + n * rng.normal(0, 1) * amp * np.hypot(*d), b]
        pts = new
    return np.array(pts)

def along(pts, frac):
    """The first part of a path (0..1 of its length)."""
    seg = np.hypot(*np.diff(pts, axis=0).T); L = np.r_[0, np.cumsum(seg)]; want = L[-1] * frac
    k = int(np.searchsorted(L, want));
    if k == 0: return pts[:1]
    if k >= len(pts): return pts
    f = (want - L[k - 1]) / max(seg[k - 1], 1e-6)
    return np.vstack([pts[:k], pts[k - 1] + (pts[k] - pts[k - 1]) * f])

def stroke(layer, pts, w0, w1, v=1.0):
    if len(pts) < 2: return
    n = len(pts) - 1
    for k in range(n):
        w = w0 + (w1 - w0) * k / n
        cv2.line(layer, tuple(int(c) for c in pts[k] * S * 16), tuple(int(c) for c in pts[k + 1] * S * 16), float(v), max(1, int(round(w * S))), cv2.LINE_AA, 4)

def dune_seven():
    seven = [(22, 75), (134, 60), (106, 118), (84, 168), (56, 226)]
    cl1, cl2 = noise(31, 3), noise(32, 5)
    base = mix(rgb('#1d0a44'), rgb('#080216'), smooth(0, .9, V)[..., None])
    storm = smooth(.42, .78, cl1 * .65 + cl2 * .35 + .22 * (1 - V) - .04)
    base = base + storm[..., None] * rgb('#54249f') * (.75 * (1 - V) + .12)[..., None]
    # a dark ridge of dunes along the hem
    ridge = .885 + .028 * np.sin(U * 5 + .6) + .012 * np.sin(U * 13)
    base = mix(base, rgb('#0a0318') + (noise(8, 6) * .10)[..., None] * rgb('#7a3fe0'), smooth(-.002, .002, V - ridge)[..., None])
    b = border_dist(); trim = np.exp(-((b - 5.5) / .8) ** 2)
    base = base + trim[..., None] * rgb('#7c3fe0') * .7
    base = fabric(np.clip(base, 0, 1), 2)
    N, FPS = 64, 20
    r = np.random.default_rng(77)
    # the 7 it settles into: hand-placed zigzags, like a real bolt
    home = np.array([(22, 75), (44, 68), (52, 75), (84, 66), (92, 72), (134, 60), (112, 102), (119, 106), (93, 146), (101, 150), (76, 186), (81, 189), (56, 226)], np.float32)
    dense = np.vstack([np.linspace(a, b, 8, endpoint=False) for a, b in zip(home, home[1:])] + [home[-1:]])
    def bolt(layer, pts, w, v=1.0):
        """A stroke with pointed ends, thickest at the corner of the 7."""
        n = len(pts) - 1
        for k in range(n):
            u = k / n; ww = w * (min(1, u / .22) ** .7) * (1 - max(0, (u - .45) / .55) ** 1.4 * .9)
            cv2.line(layer, tuple(int(c) for c in pts[k] * S * 16), tuple(int(c) for c in pts[k + 1] * S * 16), float(v), max(1, int(round(ww * S))), cv2.LINE_AA, 4)
    glows = []
    STRIKE, LAND = 10, 16                                           # frames: starts, hits the ground
    for i in range(N):
        t = i / N; rng = np.random.default_rng(1000 + i // 2)
        L = np.zeros((H, W, 3), np.float32)
        hot = np.zeros((H * S, W * S), np.float32); thin = hot.copy(); ghost = hot.copy()
        # power of the 7: strikes, blinks, holds with a crackle, dies out before the loop ends
        if i < STRIKE: p = 0
        elif i < LAND: p = 1
        else:
            k = i - LAND
            p = {0: 1.25, 1: 1.2, 2: .35, 3: 1.1, 4: .6, 5: 1.1}.get(k, .92 + .08 * math.sin(i * 2.3))
            p *= 1 - float(smooth(46, 61, i))
        flash = {LAND: 1, LAND + 1: .8, LAND + 2: .25, LAND + 3: .6, LAND + 4: .3, LAND + 5: .2}.get(i, 0)
        if STRIKE <= i < LAND:                                      # the leader races along the 7
            f = ((i - STRIKE + 1) / (LAND - STRIKE)) ** 1.15
            path = np.vstack([jag([(20, -6), (8, 36), (22, 75)], .13, rng, 3), along(jag(seven, .085, rng, 3), f)])
            stroke(hot, path, 2.6, 2.0); tip = path[-1]
            for _ in range(5):
                a = path[int(rng.integers(len(path) // 3, len(path)))]
                e = a + np.array([rng.uniform(-38, 38), rng.uniform(12, 46)]); stroke(thin, jag([a, e], .16, rng, 3), 1.1, .4, .8)
            cv2.circle(hot, tuple(int(c) for c in tip * S * 16), int(3.2 * S * 16), 1.0, -1, cv2.LINE_AA, 4)
        elif p > .01:                                               # it stays as the 7
            settle = float(smooth(LAND, LAND + 9, i))
            wild = jag(seven, .085, rng, 3)
            seg = np.r_[0, np.cumsum(np.hypot(*np.diff(wild, axis=0).T))]; hs = np.r_[0, np.cumsum(np.hypot(*np.diff(dense, axis=0).T))]
            wild = np.c_[np.interp(hs / hs[-1], seg / seg[-1], wild[:, 0]), np.interp(hs / hs[-1], seg / seg[-1], wild[:, 1])]
            path = wild * (1 - settle) + dense * settle + rng.normal(0, .35, dense.shape)
            bolt(hot, path, 3.2 + 2.6 * settle)
            bolt(ghost, dense, 12.5, settle)
            if i < LAND + 6: stroke(thin, jag([(20, -6), (8, 36), (22, 75)], .13, rng, 3), 2.2, 2.0, 1)
            live = 1 - float(smooth(44, 58, i))
            for q in range(5 if i < LAND + 7 else 3):              # side sparks
                if rng.random() > live: continue
                a = path[int(rng.integers(2, len(path) - 2))]; s = 1.0 if i < LAND + 7 else .55
                e = a + np.array([rng.uniform(-44, 44), rng.uniform(-14, 34)]) * s
                stroke(thin, jag([a, e], .17, rng, 3), 1.0, .35, .85)
        hot, thin, ghost = down(hot), down(thin), down(ghost)
        if p > 0:
            L += p * ((hot * 1.9)[..., None] * rgb('#f6e6ff') + (thin * .95)[..., None] * rgb('#dcb4ff') + (ghost * .85)[..., None] * rgb('#8f35ff'))
            src = hot + .55 * thin + .3 * ghost
            L += p * ((glowblur(src, 2.2) * 1.05)[..., None] * rgb('#c07cff') + (glowblur(src, 7) * 1.35)[..., None] * rgb('#8a35ff') + (glowblur(src, 22) * 1.5)[..., None] * rgb('#5b18e0'))
        # storm: slow shimmer, small flickers before the strike, big flash when it lands
        sheet_l = storm * (1 - V) ** 1.1
        flick = {3: .35, 4: .12, 7: .55, 8: .3, 9: .15, 52: .18, 53: .08}.get(i, 0)
        L += (sheet_l * (.10 + .05 * math.sin(TAU * t) + .9 * flick + .9 * flash))[..., None] * rgb('#a566ff')
        L += (flash * .22) * rgb('#8d45ff')
        # ground hit: spreading light and sparks
        k = i - LAND
        if 0 <= k < 16:
            g = math.exp(-k / 4.5); d = np.hypot((xx - 56) * .55, (yy - 228) * 1.5)
            L += (np.exp(-(d / (8 + k * 2.2)) ** 2) * g * 1.1)[..., None] * rgb('#e6c8ff')
            L += (np.exp(-((d - 5 - k * 4.2) / 2.6) ** 2) * g * .6)[..., None] * rgb('#b472ff')
            sp = np.zeros((H * 2, W * 2), np.float32); rr = np.random.default_rng(5)
            for _ in range(22):
                vx, vy = rr.normal(0, 3.6), -rr.uniform(2, 7.5); x, y = 56 + vx * k, 225 + vy * k + .34 * k * k
                x2, y2 = x - vx * .8, y - (vy + .68 * k) * .8
                cv2.line(sp, (int(x * 32), int(y * 32)), (int(x2 * 32), int(y2 * 32)), max(0., 1 - k / 15), 2, cv2.LINE_AA, 4)
            sp = cv2.resize(sp, (W, H), interpolation=cv2.INTER_AREA)
            L += (sp * 1.2 + glowblur(sp, 2) * 1.8)[..., None] * rgb('#cf95ff')
        L += (motes(i, N, 12, 14) * .55)[..., None] * rgb('#b27aff')
        L += (trim * (.14 + .5 * p * .5 + .6 * flash))[..., None] * rgb('#b472ff')
        h = np.clip(hot * p, 0, 1)[..., None]; L = L * (1 - h) + np.array([1.0, .95, 1.0], np.float32) * h
        glows.append(emit(L))
    publish('dune_seven', base, glows, 34, lining_of(22), rgb('#2a0e62'))

if __name__ == '__main__':
    os.makedirs(OUT, exist_ok=True)
    dune_d(); dune_seven()
