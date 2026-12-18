"""Mikraze x Mikra collab, the Blaze set. Run: python3 mikra_capes.py <capes folder> [preview folder]
Same files as dune_capes.py (<id>.png, _base, _glow, _glow_small). 64 frames, every one loops cleanly."""
import sys, math
import numpy as np, cv2
import dune_capes as dc
from dune_capes import W, H, S, TAU, rgb, blur, glowblur, down, smooth, mix, noise, fabric, border_dist, emit, jag, along, stroke, publish, xx, yy, U, V

dc.ELYTRA = ['#2a0804', '#8a2a08', '#ffc27a', '#ff5a1f']
N = 64

def periodic(seed, t, kx=(1, 5), kt=(1, 3), n=14, stretch=1.0, lean=0.0):
    """Wavy noise that repeats exactly every loop (whole numbers of waves in time and across the cape)."""
    r = np.random.default_rng(seed); out = np.zeros((H, W), np.float32); tot = 0
    for _ in range(n):
        fx = int(r.integers(*kx)) * r.choice([-1, 1]); fy = r.uniform(1, 6) / stretch; ft = int(r.integers(*kt)); ph = r.uniform(0, TAU)
        a = 1 / (abs(fx) + fy) ** .8
        out += a * np.sin(TAU * (fx * U + fy * V + lean * V * fx - ft * t) + ph); tot += a
    return out / tot * .5 + .5

def fft_noise(seed, h, w, beta=2.2, sx=1.0, sy=1.0):
    """Cloud noise that wraps around at every edge (so it can scroll forever without a seam)."""
    r = np.random.default_rng(seed)
    fy = np.fft.fftfreq(h)[:, None] * sy; fx = np.fft.fftfreq(w)[None, :] * sx
    f = np.hypot(fx, fy); f[0, 0] = 1
    spec = (r.normal(size=(h, w)) + 1j * r.normal(size=(h, w))) / f ** (beta / 2)
    spec[0, 0] = 0
    n = np.real(np.fft.ifft2(spec)).astype(np.float32)
    return (n - n.mean()) / (n.std() * 4) + .5

def scroll(tex, dx, dy, warp_x=None, warp_y=None):
    """Samples a wrapping texture at the cape's pixels, moved by (dx, dy) texture pixels."""
    h, w = tex.shape
    mx = (xx * (w / W) * .5 + dx) % w; my = (yy * (h / H) * .5 + dy) % h
    if warp_x is not None: mx = (mx + warp_x) % w
    if warp_y is not None: my = (my + warp_y) % h
    return cv2.remap(tex, mx.astype(np.float32), my.astype(np.float32), cv2.INTER_LINEAR, borderMode=cv2.BORDER_WRAP)

def emit(light):
    """Like dune_capes.emit, but over-bright light turns yellow-white, the way fire does."""
    light = light + np.maximum(light.max(-1, keepdims=True) - 1, 0) * np.array([.2, .55, .5], np.float32) * .6
    a = np.clip(light.max(-1), 0, 1)
    return np.dstack([light / np.maximum(light.max(-1, keepdims=True), 1e-4), a])

RAMP = [(0, '#5a0a02'), (.35, '#d8240a'), (.6, '#ff6a12'), (.82, '#ffaa2e'), (1, '#fff0b8')]
def fire(v, k=1.0):
    """Fire colours for 0..1 heat: dark red, red, orange, gold, white-hot."""
    v = np.clip(v, 0, 1); out = np.zeros(v.shape + (3,), np.float32)
    for (a, ca), (b, cb) in zip(RAMP, RAMP[1:]):
        m = (v >= a) & (v <= b); f = ((v - a) / (b - a))[..., None]
        out = np.where(m[..., None], mix(rgb(ca), rgb(cb), f), out)
    return out * (v[..., None] ** .6) * k

def M(x0=34, y0=74, w=92, h=94, th=18):
    l, r, t, b = x0, x0 + w, y0, y0 + h; mx = (l + r) / 2
    return [[l, b], [l, t], [l + th, t], [mx, t + h * .48], [r - th, t], [r, t], [r, b], [r - th, b], [r - th, t + h * .38], [mx, t + h * .48 + th * 1.1], [l + th, t + h * .38], [l + th, b]]

def letter(poly):
    big = np.zeros((H * S, W * S), np.uint8)
    cv2.fillPoly(big, [np.round(np.array(poly) * S * 16).astype(np.int32)], 255, cv2.LINE_AA, 4)
    dist = cv2.distanceTransform((big > 127).astype(np.uint8), cv2.DIST_L2, 5) / S
    gx, gy = cv2.Sobel(blur(dist, 3), cv2.CV_32F, 1, 0), cv2.Sobel(blur(dist, 3), cv2.CV_32F, 0, 1)
    bevel = down(np.where(dist < 4.5, np.clip(-(gx * .5 + gy * .85) * S / 8, -1, 1), 0))
    return down(big.astype(np.float32) / 255), down(dist), bevel

def lining(seed):
    l = mix(rgb('#2a0a06'), rgb('#100404'), V[..., None]) * (0.85 + .35 * noise(seed, 4))[..., None]
    return fabric(np.broadcast_to(l, (H, W, 3)).copy(), seed)

def embers(i, seed, count, size=(.4, 1.1), drift=0.0):
    """Sparks rising; each makes whole trips per loop so nothing jumps."""
    r = np.random.default_rng(seed); a = np.zeros((H * 2, W * 2), np.float32); t = i / N
    for _ in range(count):
        x0, ph, sw, sz, sp = r.random(), r.random(), r.uniform(2, 8), r.uniform(*size), int(r.integers(1, 3))
        p = (t * sp + ph) % 1
        x = ((x0 + drift * p) % 1 * .9 + .05) * W + sw * math.sin(TAU * (p + ph)); y = H * (1.03 - 1.06 * p)
        tw = math.sin(math.pi * p) * (.6 + .4 * math.sin(TAU * (3 * t + ph)))
        cv2.circle(a, (int(x * 32), int(y * 32)), int(sz * 32), float(max(tw, 0)), -1, cv2.LINE_AA, 4)
    a = cv2.resize(a, (W, H), interpolation=cv2.INTER_AREA)
    return a + 1.6 * glowblur(a, 2.2)

def trim(base, col, at=5.5):
    t = np.exp(-((border_dist() - at) / .8) ** 2)
    return base + t[..., None] * rgb(col) * .75, t

# ------------------------------------------------------------------ 1. Forged M: fire whooshes across it

def forged():
    let, D, bev = letter(M())
    base = mix(rgb('#2a0a06'), rgb('#0b0404'), smooth(0, 1, V)[..., None]) + (noise(3, 3) - .5)[..., None] * rgb('#5a1a0a') * .35
    base = base * (1 - .6 * blur(let, 5))[..., None]
    base, tr = trim(base, '#ff6a1f')
    base = fabric(np.clip(base, 0, 1), 1)
    metal = mix(rgb('#ffd27a'), rgb('#7a2408'), smooth(74, 168, yy)[..., None]) + bev[..., None] * np.array([.35, .25, .15], np.float32)
    base = mix(base, np.clip(metal, 0, 1), let[..., None])
    edge = np.exp(-((D - 1) / .9) ** 2) * let
    # Fire: wrapping noise stretched sideways (wind), scrolled right a whole number of times per loop.
    big = fft_noise(7, 256, 256, beta=2.6, sx=3.0, sy=1.0)
    fine = fft_noise(8, 256, 256, beta=2.0, sx=2.5, sy=1.0)
    warp = fft_noise(9, 256, 256, beta=3.0)
    glows = []
    for i in range(N):
        t = i / N
        # Two gusts a loop, each sweeping left to right across the whole cape (off-screen at both ends).
        gust = np.zeros((H, W), np.float32)
        for g0 in (0, .5):
            c = -.6 + 2.2 * ((t + g0) * 2 % 1)
            lead = U - c + .25 * (V - .5)                          # leading edge leans with the wind
            gust = np.maximum(gust, np.exp(-(lead / .26) ** 2 * (lead > 0) - (lead / .6) ** 2 * (lead <= 0)))
        wy = scroll(warp, -256 * t, 0) * 30
        n = scroll(big, -512 * t, 0, warp_y=wy)
        n2 = scroll(fine, -768 * t, 0, warp_y=wy * .6)
        band = np.exp(-((V - .5) / .34) ** 2)
        f = (n * .7 + n2 * .3 - .5) * 2.4 + gust * (.75 + .2 * band) - .62
        flame = smooth(.0, .5, f)
        heat = blur(gust, 6) * let                                 # the metal glows where the fire passes
        L = fire(flame * (.75 + .3 * n2), 1.25) + (glowblur(flame, 5) * .35)[..., None] * rgb('#ff3d0a')
        L += (heat * 1.1)[..., None] * rgb('#ffb347') + (heat ** 2 * edge * 1.2)[..., None] * rgb('#fff6e0') + (edge * .35)[..., None] * rgb('#ffd27a')
        L += (glowblur(let, 4) * (1 - let) * (.15 + .5 * gust))[..., None] * rgb('#ff6a1f')
        L += (embers(i, 11, 34, drift=.6) * (.7 + .5 * gust))[..., None] * rgb('#ffb34a')
        L += (tr * (.25 + .35 * gust.max()))[..., None] * rgb('#ff8a3d')
        glows.append(emit(L))
    publish('mikra_forged', base, glows, 20, lining(21), rgb('#5a1a06'))

# ------------------------------------------------------------------ 2. Ember Storm: lightning strikes the obsidian

def storm():
    cr = noise(21, 5); veins = np.exp(-((cr - .5) / .025) ** 2) + .6 * np.exp(-((noise(22, 9) - .5) / .02) ** 2)
    veins = np.clip(veins, 0, 1) * smooth(.12, .3, V)
    clouds = smooth(.45, .8, noise(24, 3) * .6 + noise(25, 6) * .4 + .35 * (1 - V) - .1) * (1 - smooth(.1, .3, V))
    base = mix(rgb('#1a0c0e'), rgb('#060304'), V[..., None]) * (0.7 + .6 * noise(23, 8))[..., None]
    base = base + clouds[..., None] * rgb('#3a1410') * .8
    base, tr = trim(base, '#ff5a1f')
    base = fabric(np.clip(base, 0, 1), 2)
    let, D, _ = letter(M(62, 112, 36, 32, 7))
    # Strikes: frame, where it lands, seed. The second hits the M.
    strikes = [(6, (40, 228), 3), (30, (80, 128), 5), (48, (122, 214), 7)]
    yx = np.stack([yy, xx], -1)
    glows = []
    for i in range(N):
        t = i / N
        flow = .5 + .5 * np.sin(TAU * (V * 2.5 - t) + U * 3)
        L = (veins * (.25 + .5 * flow))[..., None] * rgb('#ff4a12') + (veins * flow ** 4 * .6)[..., None] * rgb('#ffd27a')
        mflare = 0.0
        for f0, (gx, gy), sd in strikes:
            k = (i - f0) % N
            if k > 18: continue
            rng = np.random.default_rng(sd * 100 + min(k, 6) // 2)
            # the bolt: races down in 3 frames, flickers, fades
            if k <= 9:
                path = jag([(gx + rng.uniform(-30, 30), -6), (gx + rng.uniform(-14, 14), gy * .5), (gx, gy)], .11, rng, 4)
                grow = min(1, (k + 1) / 3)
                hot = np.zeros((H * S, W * S), np.float32); thin = hot.copy()
                stroke(hot, along(path, grow), 2.6, 1.6)
                for _ in range(4 if k < 4 else 2):
                    a = path[int(rng.integers(len(path) // 5, len(path) - 2))]
                    stroke(thin, jag([a, a + np.array([rng.uniform(-36, 36), rng.uniform(10, 44)])], .17, rng, 3), 1.0, .3, .9)
                hot, thin = down(hot), down(thin)
                p = {0: 1, 1: 1, 2: 1.2, 3: 1.3, 4: .4, 5: 1.1, 6: .7, 7: .9, 8: .4, 9: .15}[k]
                src = hot + .5 * thin
                L += p * ((hot * 1.8)[..., None] * rgb('#fff4e6') + (thin * .9)[..., None] * rgb('#ffd6a0')
                          + (glowblur(src, 2.2))[..., None] * rgb('#ffb060') + (glowblur(src, 7) * 1.3)[..., None] * rgb('#ff6a1f') + (glowblur(src, 22) * 1.2)[..., None] * rgb('#ff2d1a'))
                if k < 6:
                    L += (clouds * (1.0 if k in (2, 3) else .45) * p)[..., None] * rgb('#ff9a5a')
                    L += .12 * p * rgb('#ff6a3a') * (k in (2, 3))
            if k >= 2:
                # the hit sends a wave of light out along the lava veins
                d = np.hypot(xx - gx, yy - gy); kk = k - 2
                wave = np.exp(-((d - kk * 9) / 6) ** 2) * math.exp(-kk / 7)
                L += (veins * wave * 2.2)[..., None] * rgb('#ffcf7a') + (np.exp(-(d / (6 + kk * 2)) ** 2) * math.exp(-kk / 3) * 1.2)[..., None] * rgb('#ffe2b0')
                if sd == 5: mflare = max(mflare, math.exp(-kk / 5))
        k = .5 + .5 * math.sin(TAU * t)
        L += (let * (.8 + .5 * k + 1.5 * mflare))[..., None] * rgb('#ffcf6b') + (glowblur(let, 4) * (.4 * k + 1.2 * mflare))[..., None] * rgb('#ff6a1f')
        L += (embers(i, 31, 40, size=(.35, .9)) * 1.0)[..., None] * rgb('#ffa43a')
        L += (tr * (.2 + .2 * k))[..., None] * rgb('#ff8a3d')
        glows.append(emit(L))
    publish('mikra_storm', base, glows, 34, lining(22), rgb('#3a1208'))

# ------------------------------------------------------------------ 3. Phoenix: gathers from embers, beats its wings, bursts

def phoenix():
    base = mix(rgb('#22070a'), rgb('#080305'), smooth(0, 1, np.hypot(U - .5, V - .45) * 1.6)[..., None])
    base, tr = trim(base, '#ff2d55')
    base = fabric(np.clip(base, 0, 1), 3)
    def P(pts): return np.round(np.array(pts) * S * 16).astype(np.int32)
    def bird(flap):
        m = np.zeros((H * S, W * S), np.float32); hi = m.copy(); cx, cy = 80, 104 + 4 * flap
        for side in (-1, 1):
            top = [(cx + side * 6, cy - 6)] + [(cx + side * (6 + u * 68), cy - 6 - (46 + 30 * flap) * math.sin(u * math.pi * .62) + u * u * 14) for u in np.linspace(.05, 1, 16)]
            bot = [(cx + side * (6 + u * 68), cy + 16 - u * (10 + 34 * flap) + math.sin(u * TAU * 3.5) * 5 * u) for u in np.linspace(1, 0, 16)]
            cv2.fillPoly(m, [P(top + bot)], 1.0, cv2.LINE_AA, 4)
            for k in range(6):
                u = .25 + k * .13; x = cx + side * (6 + u * 68)
                cv2.line(hi, tuple(P([(x, cy - 30 * u - 20 * flap * u)])[0]), tuple(P([(x + side * 6, cy + 12 - u * 20)])[0]), 1.0, 5, cv2.LINE_AA, 4)
        cv2.fillPoly(m, [P([[cx, cy - 34], [cx + 8, cy - 18], [cx + 7, cy + 20], [cx, cy + 44], [cx - 7, cy + 20], [cx - 8, cy - 18]])], 1.0, cv2.LINE_AA, 4)
        cv2.fillPoly(m, [P([[cx - 6, cy - 38], [cx, cy - 50], [cx + 6, cy - 38], [cx, cy - 28]])], 1.0, cv2.LINE_AA, 4)
        cv2.fillPoly(m, [P([[cx - 2, cy - 50], [cx + 3, cy - 64 - 3 * flap], [cx + 3, cy - 48]])], 1.0, cv2.LINE_AA, 4)
        return m, hi, cx, cy
    dissolve = noise(61, 7) * .7 + noise(62, 18) * .3
    r = np.random.default_rng(9); sparks = [(r.uniform(0, 1), r.uniform(0, 1), r.uniform(0, TAU), r.uniform(.4, 1.1)) for _ in range(120)]
    glows = []
    for i in range(N):
        t = i / N
        # 0-.22: forms from a spiral of embers; .22-.78: flies (two wing beats); .78-.92: bursts; .92-1: dark pause
        flap = math.sin(TAU * (smooth(.22, .78, t) * 2)) if .15 < t < .85 else 0
        m, hi, cx, cy = bird(flap)
        tails = np.zeros((H * S, W * S), np.float32)
        for k in range(5):
            a = (k - 2) * .2
            pts = [[cx + math.sin(a) * u * 70 + 5 * u * math.sin(TAU * t * 2 + u * 5 + k), cy + 40 + u * 96] for u in np.linspace(0, 1, 16)]
            cv2.polylines(tails, [P(pts)], False, .9, int((5 - abs(k - 2)) * S), cv2.LINE_AA, 4)
            cv2.circle(tails, tuple(P([pts[-1]])[0]), int(4 * S * 16), 1.0, -1, cv2.LINE_AA, 4)
        m = down(np.maximum(m, tails)); hi = down(hi)
        form, burst = float(smooth(.04, .24, t)), float(smooth(.78, .9, t))
        shown = form * (1 - burst)
        th = form * 1.15 if t < .78 else burst * 1.15
        cut = smooth(dissolve - .05, dissolve + .05, np.float32(th))
        vis = m * (cut if t < .78 else 1 - cut)
        edge = m * np.exp(-((dissolve - th) / .04) ** 2) * float(0 < form < 1 or 0 < burst < 1)
        n = .5 + .5 * np.sin(TAU * (V * 3 - t * 3) + U * 4 + dissolve * 6)
        body = vis * (.55 + .45 * n)
        core = glowblur(vis, 3) * vis
        L = fire(body * .75 + core * .3, 1.2) + (hi * vis * .6)[..., None] * rgb('#ffd27a')
        L += (edge * 2.0)[..., None] * rgb('#ffe2a0') + (glowblur(vis, 4) * .9)[..., None] * rgb('#ff3a14') + (glowblur(vis, 16) * .6)[..., None] * rgb('#ff5a1f')
        # sparks: spiral in while it forms, blast out when it bursts
        sp = np.zeros((H * 2, W * 2), np.float32)
        for x0, y0, ang, sz in sparks:
            if t < .26:
                p = smooth(0, .24, t - x0 * .05); rad = (1 - p) * 90 + 6
                a2 = ang + (1 - p) * 3.0; x = cx + math.cos(a2) * rad * (.4 + x0); y = cy + 10 + math.sin(a2) * rad * (.6 + y0); lv = math.sin(math.pi * min(p, 1)) * (t < .25)
            elif t > .76:
                p = smooth(.76, 1.0, t); rad = 8 + p * 120 * (.5 + x0)
                x = cx + math.cos(ang) * rad; y = cy + 20 + math.sin(ang) * rad * .9 - p * 40 * y0; lv = (1 - p) * 1.2
            else:
                continue
            cv2.circle(sp, (int(x * 32), int(y * 32)), int(sz * 32), float(max(lv, 0)), -1, cv2.LINE_AA, 4)
        sp = cv2.resize(sp, (W, H), interpolation=cv2.INTER_AREA)
        L += (sp * 1.3 + glowblur(sp, 2.2) * 1.6)[..., None] * rgb('#ffb34a')
        flash = math.exp(-((t - .8) / .025) ** 2)
        L += (np.exp(-((np.hypot(xx - cx, yy - cy - 10)) / (20 + 60 * burst)) ** 2) * flash * 1.4)[..., None] * rgb('#ffe2b0')
        L += (embers(i, 51, 18) * .8)[..., None] * rgb('#ff9a3a')
        L += (tr * (.2 + .35 * shown + .6 * flash))[..., None] * rgb('#ff4a5e')
        glows.append(emit(L))
    publish('mikra_phoenix', base, glows, 34, lining(23), rgb('#4a0a10'))

if __name__ == '__main__':
    which = sys.argv[3:] or ['forged', 'storm', 'phoenix']
    for w in which: globals()[w]()
