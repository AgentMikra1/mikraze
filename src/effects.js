// Mikraze visual effects: background embers, ember bursts, button ripples, sliding glows.
// Everything pauses when the window is hidden, so it costs nothing while you play.
(function () {
  const FX = (window.FX = {});
  let level = "full";
  try { level = localStorage.getItem("mikraze-fx") || "full"; } catch {}
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // ---------- background embers ----------
  const bg = document.getElementById("embers");
  const bctx = bg.getContext("2d");
  const DPR = Math.min(window.devicePixelRatio || 1, 1.5);
  let W = 0, H = 0, embers = [], running = false, last = 0;
  const COLORS = ["255,45,85", "255,90,31", "255,140,40", "255,194,61"];

  function resize() {
    W = window.innerWidth; H = window.innerHeight;
    for (const c of [bg, burstCanvas]) { c.width = W * DPR; c.height = H * DPR; }
    bctx.setTransform(DPR, 0, 0, DPR, 0, 0);
    kctx.setTransform(DPR, 0, 0, DPR, 0, 0);
  }
  function spawn(initial) {
    return {
      x: Math.random() * W,
      y: initial ? Math.random() * H : H + 10,
      r: 0.6 + Math.random() * 2.2,
      vy: 12 + Math.random() * 40,
      sway: 10 + Math.random() * 30,
      phase: Math.random() * Math.PI * 2,
      life: 0.4 + Math.random() * 0.6,
      c: COLORS[(Math.random() * COLORS.length) | 0],
    };
  }
  function frame(t) {
    if (!running) return;
    const dt = Math.min((t - last) / 1000 || 0, 0.05);
    last = t;
    bctx.clearRect(0, 0, W, H);
    bctx.globalCompositeOperation = "lighter";
    for (const e of embers) {
      e.y -= e.vy * dt;
      e.phase += dt * 1.5;
      const x = e.x + Math.sin(e.phase) * e.sway;
      const fade = Math.max(0, Math.min(1, e.y / H)) * e.life;
      if (e.y < -10) Object.assign(e, spawn(false));
      bctx.fillStyle = `rgba(${e.c},${fade * 0.85})`;
      bctx.beginPath(); bctx.arc(x, e.y, e.r, 0, 6.283); bctx.fill();
      bctx.fillStyle = `rgba(${e.c},${fade * 0.12})`;
      bctx.beginPath(); bctx.arc(x, e.y, e.r * 4, 0, 6.283); bctx.fill();
    }
    requestAnimationFrame(frame);
  }
  function startEmbers() {
    if (running || level !== "full" || reduced || document.hidden) return;
    running = true; last = performance.now();
    requestAnimationFrame(frame);
  }
  function stopEmbers() { running = false; }

  // ---------- ember burst (Play button, installs) ----------
  const burstCanvas = document.getElementById("burst");
  const kctx = burstCanvas.getContext("2d");
  let sparks = [], bursting = false, blast = 0;
  FX.burst = function (x, y, count = 70) {
    if (level === "off" || reduced) return;
    for (let i = 0; i < count; i++) {
      const a = Math.random() * Math.PI * 2, s = 120 + Math.random() * 520;
      sparks.push({ x, y, vx: Math.cos(a) * s, vy: Math.sin(a) * s - 120, life: 1, decay: 0.8 + Math.random() * 1.4, r: 1 + Math.random() * 2.6, c: COLORS[(Math.random() * 4) | 0] });
    }
    blast = 1;
    if (!bursting) { bursting = true; let lt = performance.now(); requestAnimationFrame(function step(t) {
      const dt = Math.min((t - lt) / 1000, 0.05); lt = t;
      kctx.clearRect(0, 0, W, H);
      kctx.globalCompositeOperation = "lighter";
      if (blast > 0) {
        const g = kctx.createRadialGradient(x, y, 0, x, y, 260 * (1.2 - blast));
        g.addColorStop(0, `rgba(255,170,80,${0.35 * blast})`); g.addColorStop(1, "rgba(255,60,40,0)");
        kctx.fillStyle = g; kctx.fillRect(0, 0, W, H); blast -= dt * 2.5;
      }
      sparks = sparks.filter((p) => (p.life -= p.decay * dt) > 0);
      for (const p of sparks) {
        p.vy += 520 * dt; p.vx *= 0.985; p.x += p.vx * dt; p.y += p.vy * dt;
        kctx.strokeStyle = `rgba(${p.c},${p.life})`; kctx.lineWidth = p.r;
        kctx.beginPath(); kctx.moveTo(p.x, p.y); kctx.lineTo(p.x - p.vx * 0.03, p.y - p.vy * 0.03); kctx.stroke();
      }
      if (sparks.length || blast > 0) requestAnimationFrame(step); else { bursting = false; kctx.clearRect(0, 0, W, H); }
    }); }
  };
  FX.burstAt = function (el, count) {
    const r = el.getBoundingClientRect();
    FX.burst(r.left + r.width / 2, r.top + r.height / 2, count);
  };

  // ---------- click ripples on buttons ----------
  document.addEventListener("pointerdown", (e) => {
    const b = e.target.closest(".btn, .play, .new-card");
    if (!b || level === "off" || b.disabled) return;
    const r = b.getBoundingClientRect(), size = Math.max(r.width, r.height);
    const s = document.createElement("span");
    s.className = "ripple";
    s.style.cssText = `width:${size}px;height:${size}px;left:${e.clientX - r.left - size / 2}px;top:${e.clientY - r.top - size / 2}px`;
    b.appendChild(s);
    setTimeout(() => s.remove(), 650);
  });

  // ---------- sliding glow under the active tab / segment ----------
  FX.moveGlow = function (glow, active) {
    if (!glow || !active) return;
    glow.style.left = active.offsetLeft + "px";
    glow.style.width = active.offsetWidth + "px";
  };

  // ---------- range sliders fill with fire ----------
  FX.paintRange = function (input) {
    const pct = ((input.value - input.min) / (input.max - input.min)) * 100;
    input.style.setProperty("--fill", pct + "%");
  };
  document.addEventListener("input", (e) => { if (e.target.type === "range") FX.paintRange(e.target); });

  // ---------- count-up numbers ----------
  FX.countUp = function (el, to, suffix = "") {
    if (level === "off" || reduced) { el.textContent = to + suffix; return; }
    const start = performance.now(), dur = 700;
    (function tick(t) {
      const k = Math.min(1, (t - start) / dur), eased = 1 - Math.pow(1 - k, 3);
      el.textContent = Math.round(to * eased) + suffix;
      if (k < 1) requestAnimationFrame(tick);
    })(start);
  };

  // ---------- levels ----------
  FX.level = () => level;
  FX.setLevel = function (l) {
    level = l;
    try { localStorage.setItem("mikraze-fx", l); } catch {}
    document.body.classList.remove("fx-lite", "fx-off");
    if (l !== "full") document.body.classList.add("fx-" + l);
    if (l === "full") startEmbers(); else { stopEmbers(); bctx.clearRect(0, 0, W, H); }
  };

  FX.hideSplash = function () {
    const s = document.getElementById("splash");
    const wait = level === "off" || reduced ? 0 : 1300;
    setTimeout(() => { s.classList.add("gone"); setTimeout(() => s.remove(), 700); }, wait);
  };

  window.addEventListener("resize", resize);
  document.addEventListener("visibilitychange", () => (document.hidden ? stopEmbers() : startEmbers()));
  resize();
  embers = Array.from({ length: 70 }, () => spawn(true));
  FX.setLevel(level);
})();
