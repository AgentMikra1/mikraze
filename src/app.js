// Mikraze UI. Plain JS, no framework: keeps the launcher small and fast.
const appWindow = window.__TAURI__.window.getCurrentWindow();
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const mb = (v) => (v >= 1024 ? `${(v / 1024).toFixed(v % 1024 ? 1 : 0)} GB` : `${v} MB`);
const fmtNum = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${(n / 1e3).toFixed(0)}k` : `${n}`);
const RENDER_NAMES = { auto: "Auto", vulkan: "Vulkan", opengl: "OpenGL" };

const state = {
  profiles: [],
  accounts: [],
  settings: null,
  vulkan: false,
  perfMods: [],
  current: null, // selected profile id
  running: new Set(),
  busy: new Set(),
  starting: new Set(), // Prism is opening the game
  log: {}, // profile id -> lines
  browse: { kind: "mod", q: "", offset: 0, total: 0 },
  view: "profile", // or "replays"
  replays: [],
  rp: { kind: "all", source: "", q: "" },
  versions: null, // Fabric-supported Minecraft versions (for import)
  prism: null, // Prism Launcher info, when installed
  playtime: {}, // profile id -> seconds played
  pc: null, // this PC's specs + what suits it (read on every PC Mikraze runs on)
  health: {}, // profile id -> { key, report }
  crashes: {}, // profile id -> diagnosis of its last session's crash
  runStart: {}, // profile id -> ms when the current session started (live counter)
  skins: {}, // "local:<uuid>" / "prism:<name>" -> { data_url, default_name }
};

// Mirrors the backend's choice of how Play starts the game.
function playVia() {
  const s = state.settings || {};
  const active = state.accounts.find((a) => a.active);
  const prismReady = !!(state.prism && state.prism.accounts.length);
  if (s.launch_mode === "prism") return "prism";
  if (s.launch_mode === "direct") return "direct";
  if (s.account_source === "prism") return "prism";
  if (s.account_source === "local") return "direct";
  return active?.kind !== "microsoft" && prismReady ? "prism" : "direct";
}
function prismAccount() {
  const p = state.prism;
  if (!p) return null;
  return p.accounts.includes(state.settings.prism_account) ? state.settings.prism_account : p.default_account || p.accounts[0] || null;
}

// ---------- helpers ----------
function toast(msg, detail = "", error = false, action = null) {
  const el = document.createElement("div");
  const life = error ? 9000 : action ? 12000 : 5000;
  el.className = "toast" + (error ? " error" : "") + (action ? " has-action" : "");
  el.style.setProperty("--life", life + "ms");
  el.innerHTML = `<b>${esc(msg)}</b>` + (detail ? `<small>${esc(detail)}</small>` : "");
  const close = () => { el.classList.add("out"); setTimeout(() => el.remove(), 300); };
  if (action) {
    const btn = document.createElement("button");
    btn.className = "btn small hot toast-act";
    btn.textContent = action.label;
    btn.onclick = () => { close(); action.run(); };
    el.appendChild(btn);
    if (action.onClick) { el.style.cursor = "pointer"; el.onclick = (e) => { if (e.target !== btn) { close(); action.onClick(); } }; }
  }
  $("toasts").appendChild(el);
  setTimeout(close, life);
}

async function call(cmd, args, { quiet = false } = {}) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    if (!quiet) toast("Something went wrong", String(e), true);
    throw e;
  }
}

function reportToast(report, label) {
  if (!report) return;
  const added = report.installed.length;
  const skipped = report.skipped.map((s) => `${s.name}: ${s.reason}`).join(" · ");
  if (added || skipped) toast(added ? `${label}: added ${added}` : label, skipped ? `Skipped: ${skipped}` : report.installed.join(", "));
}

// Playtime: saved seconds + the session that's running right now.
function playSecs(id) {
  const live = state.runStart[id] ? (Date.now() - state.runStart[id]) / 1000 : 0;
  return (state.playtime[id] || 0) + live;
}
function fmtPlay(sec, long = false) {
  sec = Math.floor(sec);
  if (sec < 60) return long ? "Not played yet" : "0m";
  const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60);
  if (h >= 100) return `${h}h`;
  return h ? `${h}h ${m}m` : `${m}m`;
}
async function refreshPlaytime() {
  try { state.playtime = await call("playtimes", {}, { quiet: true }); } catch { return; }
  updatePlayChips();
}
function updatePlayChips() {
  document.querySelectorAll("[data-play]").forEach((el) => {
    const s = playSecs(el.dataset.play);
    el.textContent = el.dataset.long ? fmtPlay(s, true) : fmtPlay(s);
  });
}

const profile = () => state.profiles.find((p) => p.id === state.current);

function upsertProfile(p) {
  const i = state.profiles.findIndex((x) => x.id === p.id);
  if (i >= 0) state.profiles[i] = p;
  else state.profiles.unshift(p);
}

function usesVulkan(p) {
  return p.renderer === "vulkan" || (p.renderer === "auto" && state.vulkan);
}

function vanillaVulkan(v) {
  const [maj, min] = v.split(/[^0-9]/).map(Number);
  return maj > 26 || (maj === 26 && min >= 2);
}

// ---------- rendering ----------
function renderSidebar() {
  $("profile-list").innerHTML = state.profiles
    .map((p, i) => `
      <button class="pcard ${p.id === state.current ? "active" : ""}" data-id="${p.id}" style="--i:${i}">
        <span class="ver">${esc(p.mc_version)}</span>
        <span class="pinfo">
          <span class="pname">${esc(p.name)}</span>
          <span class="psub">${state.running.has(p.id) ? `<span class="live">● In game · <span data-play="${p.id}"></span></span>` : `${usesVulkan(p) ? "Vulkan" : "OpenGL"} · ${p.content.filter((c) => c.kind === "mod").length} mods`}</span>
          ${playSecs(p.id) >= 60 && !state.running.has(p.id) ? `<span class="pplay">⏱ <span data-play="${p.id}"></span>&nbsp;played</span>` : ""}
        </span>
      </button>`)
    .join("");
  $("profile-count").textContent = state.profiles.length;
  const onProfiles = state.view === "profile";
  $("empty").classList.toggle("hidden", !onProfiles || state.profiles.length > 0);
  $("profile-view").classList.toggle("hidden", !onProfiles || !profile());
  $("replays-view").classList.toggle("hidden", state.view !== "replays");
  $("replays-btn").classList.toggle("active", state.view === "replays");
  $("friends-view").classList.toggle("hidden", state.view !== "friends");
  $("friends-btn").classList.toggle("active", state.view === "friends");
  if (!onProfiles) document.querySelectorAll(".pcard.active").forEach((c) => c.classList.remove("active"));
  updatePlayChips();
}

// ---------- accounts ----------
// Every account the switcher can pick: Prism accounts (online) and Mikraze's own.
function allAccounts() {
  const out = [];
  for (const p of state.prism?.profiles || []) out.push({ key: "prism:" + p.name, source: "prism", id: p.name, name: p.name, label: p.offline ? "Offline · Prism" : "Online · Prism", online: !p.offline });
  for (const a of state.accounts) out.push({ key: "local:" + a.uuid, source: "local", id: a.uuid, name: a.name, label: a.kind === "microsoft" ? "Microsoft" : "Offline" });
  return out;
}

// The account Play will use right now (mirrors the backend).
function currentAccount() {
  const list = allAccounts();
  if (playVia() === "prism") return list.find((a) => a.source === "prism" && a.id === prismAccount()) || null;
  const active = state.accounts.find((a) => a.active);
  return active ? list.find((a) => a.key === "local:" + active.uuid) : null;
}

// Skin heads: an 8x8 canvas with the face + hat layer, scaled up with crisp pixels.
const skinImages = {};
function head(key, cls = "") {
  return `<canvas class="head ${cls}" width="8" height="8" data-skin="${esc(key)}"></canvas>`;
}
function paintHeads(root = document) {
  root.querySelectorAll("canvas[data-skin]").forEach((c) => {
    const key = c.dataset.skin;
    const skin = state.skins[key];
    const ctx = c.getContext("2d");
    if (!skin) {
      // No skin yet: a warm letter tile.
      const name = key.split(":").slice(1).join(":");
      const isPrism = key.startsWith("prism:");
      const acc = allAccounts().find((a) => a.key === key);
      ctx.clearRect(0, 0, 8, 8);
      ctx.fillStyle = "#ff5a1f"; ctx.fillRect(0, 0, 8, 8);
      ctx.fillStyle = "#ffc23d"; ctx.fillRect(0, 0, 8, 2);
      c.title = acc?.name || name;
      c.classList.add("noskin");
      c.dataset.letter = ((acc?.name || name)[0] || "?").toUpperCase();
      c.parentElement?.style.setProperty("--letter", `"${c.dataset.letter}"`);
      return;
    }
    c.classList.remove("noskin");
    const draw = (img) => {
      ctx.imageSmoothingEnabled = false;
      ctx.clearRect(0, 0, 8, 8);
      ctx.drawImage(img, 8, 8, 8, 8, 0, 0, 8, 8); // face
      ctx.drawImage(img, 40, 8, 8, 8, 0, 0, 8, 8); // hat layer
    };
    let img = skinImages[key];
    if (img && img.src === skin.data_url && img.complete) return draw(img);
    img = skinImages[key] = new Image();
    img.onload = () => draw(img);
    img.src = skin.data_url;
  });
}
async function loadSkins() {
  try {
    const list = await call("account_skins", {}, { quiet: true });
    for (const e of list) if (e.skin) state.skins[e.key] = e.skin;
    paintHeads();
  } catch {}
}

function renderAccount() {
  const cur = currentAccount();
  const btnName = $("account-name");
  btnName.innerHTML = cur
    ? `<span class="acc-n">${esc(cur.name)}</span>` + (cur.source === "prism" ? ' <span class="via">via Prism</span>' : cur.label === "Offline" ? ' <span class="via off">offline</span>' : "")
    : "Add account";
  $("account-avatar").innerHTML = cur ? head(cur.key) : "?";
  $("account-avatar").classList.toggle("has-head", !!cur);

  const list = allAccounts();
  const card = (a) => {
    const on = cur && a.key === cur.key;
    return `<div class="acc-card ${on ? "on" : ""}" data-pick="${esc(a.key)}" role="button" tabindex="0">
        <span class="acc-head">${head(a.key)}</span>
        <span class="acc-info"><b>${esc(a.name)}</b><small class="${a.online ? "prism" : ""}">${a.label}</small></span>
        ${on ? '<span class="acc-check">✓</span>' : ""}
        <button class="acc-skin" data-skin-acc="${esc(a.key)}" title="Change ${esc(a.name)}'s skin">🎨</button>
        ${a.source === "local" ? `<button class="acc-x" data-remove-acc="${esc(a.id)}" title="Remove ${esc(a.name)}">✕</button>` : ""}
      </div>`;
  };
  const prismNote = "";
  $("account-menu").innerHTML =
    `<div class="acc-title">Accounts <span>${list.length}</span></div>` +
    (list.length ? `<div class="acc-list">${list.map(card).join("")}</div>` : '<div class="acc-note">No accounts yet.</div>') +
    prismNote +
    '<div class="sep"></div>' +
    `<button data-acc-action="online"><span>＋ Add online account</span><span class="tag">Microsoft</span></button>` +
    `<button data-acc-action="offline"><span>＋ Add offline account</span></button>` +
    (list.length ? `<button data-acc-action="skins"><span>🎨 Change skin</span><span class="tag">Skins</span></button>` : "") +
    (state.prism ? `<button data-acc-action="refresh"><span>↻ Refresh Prism accounts</span></button>` : "");
  paintHeads();

  const pill = $("vulkan-pill");
  pill.textContent = state.vulkan ? "Vulkan ready" : "OpenGL mode";
  pill.title = state.vulkan ? "Your GPU supports Vulkan 1.2" : "Your GPU/driver doesn't report Vulkan 1.2";
  pill.classList.toggle("ok", state.vulkan);
}

// "Add online account": open Prism, then wait for a new account to appear in it and switch to it.
let onlineWatch = null;
async function addOnlineAccount() {
  const dlg = $("dlg-online");
  const before = new Set(state.prism?.accounts || []);
  const wait = $("on-wait");
  wait.classList.remove("done");
  const opened = await call("open_prism_accounts", {}).catch(() => null);
  if (opened === null) return;
  $("on-steps").classList.toggle("hidden", !opened);
  $("on-reopen").classList.toggle("hidden", !opened);
  $("on-intro").textContent = opened
    ? "Online accounts sign in through Prism Launcher. Mikraze only reads the account's name and skin, never its login."
    : "Online accounts sign in through Prism Launcher, and it isn't installed yet. Its download page just opened: install it, sign in once with Add Microsoft, then come back here.";
  $("on-wait-text").textContent = opened ? "Waiting for the new account in Prism…" : "Waiting for Prism to be installed…";
  if (!dlg.open) dlg.showModal();
  clearInterval(onlineWatch);
  const started = Date.now();
  onlineWatch = setInterval(async () => {
    if (!dlg.open || Date.now() - started > 15 * 60 * 1000) { clearInterval(onlineWatch); return; }
    const p = await call("prism_status", { exe: null }, { quiet: true }).catch(() => null);
    if (!p) return;
    const added = p.accounts.find((a) => !before.has(a));
    if (!added) return;
    clearInterval(onlineWatch);
    state.prism = p;
    wait.classList.add("done");
    $("on-wait-text").textContent = `Added ${added}! Switching to it…`;
    await loadSkins();
    setTimeout(async () => {
      dlg.close();
      await switchAccount("prism:" + added, null);
    }, 900);
  }, 2000);
}

async function switchAccount(key, cardEl) {
  const acc = allAccounts().find((a) => a.key === key);
  const cur = currentAccount();
  if (!acc) return;
  if (cur && cur.key === key) { $("account-menu").classList.add("hidden"); return; }
  cardEl?.classList.add("switching");
  try {
    const r = await call("select_account", { source: acc.source, id: acc.id });
    state.accounts = r.accounts;
    state.settings = r.settings;
    state.prism = r.prism;
  } catch {
    cardEl?.classList.remove("switching");
    return;
  }
  const btn = $("account-btn");
  btn.classList.remove("swap");
  void btn.offsetWidth; // restart the animation
  btn.classList.add("swap");
  setTimeout(() => renderAccount(), 160); // swap the name/head mid-flip
  setTimeout(() => { $("account-menu").classList.add("hidden"); btn.classList.remove("swap"); }, 420);
  renderProfile();
  toast(`Playing as ${acc.name}`, acc.source === "prism" ? "Online, through Prism Launcher." : acc.label === "Offline" ? "Offline: singleplayer and offline-mode servers." : "");
}

function renderProfile() {
  const p = profile();
  renderSidebar();
  if (!p) return;
  $("p-name").textContent = p.name;
  const vk = usesVulkan(p);
  const mods = p.content.filter((c) => c.kind === "mod");
  const boosts = mods.filter((c) => c.auto && c.enabled).length;
  const chips = [
    `<span class="chip">MC <b>${esc(p.mc_version)}</b></span>`,
    `<span class="chip">Fabric <b>${esc(p.loader_version)}</b></span>`,
    `<span class="chip ${vk ? "vk" : ""}">${vk ? "⚡ Vulkan" : "OpenGL"}${p.renderer === "auto" ? " · auto" : ""}</span>`,
    `<span class="chip"><b data-count="${mods.length}">${mods.length}</b> mods</span>`,
    `<span class="chip ${boosts ? "" : "chip-cta"}" ${boosts ? "" : 'data-action="boost" title="Add the Mikraze boost mods"'}>🔥 <b data-count="${boosts}">${boosts}</b> boosts${boosts ? "" : " · add"}</span>`,
    `<span class="chip"><b>${mb(p.ram_mb)}</b> RAM</span>`,
    state.crashes[p.id] && !state.running.has(p.id) ? `<span class="chip chip-crash" title="What happened and how to fix it">💥 <b>Last session crashed</b> · see why</span>` : "",
    `<span class="chip chip-play ${state.running.has(p.id) ? "live" : ""}" title="Time played on this profile (Mikraze + Prism)">⏱ <b data-play="${p.id}" data-long="1"></b>${playSecs(p.id) >= 60 ? " played" : ""}</span>`,
  ];
  const meta = $("p-meta");
  const changed = meta.dataset.pid !== p.id;
  meta.innerHTML = chips.map((c, i) => c.replace('class="chip', `style="--i:${i}" class="chip`)).join("");
  updatePlayChips();
  if (changed) {
    meta.dataset.pid = p.id;
    meta.querySelectorAll("[data-count]").forEach((el) => FX.countUp(el, +el.dataset.count));
  }
  renderPlay(p);
  renderContent(p);
  renderProfileSettings(p);
  $("log").textContent = (state.log[p.id] || ["Start the game to see its log here."]).join("\n");
}

function renderPlay(p) {
  const running = state.running.has(p.id);
  const starting = state.starting.has(p.id) && !running;
  const busy = state.busy.has(p.id) || starting;
  const btn = $("play-btn");
  $("play-label").textContent = running ? "IN GAME" : starting ? "STARTING" : busy ? "LAUNCHING" : "PLAY";
  if (starting) $("play-sub").textContent = "Prism is opening Minecraft…";
  if (!busy) {
    $("play-sub").textContent = running ? "Close the game to play again" : playVia() === "prism" ? `Online via Prism${p.join_server ? " → " + p.join_server : ""}` : p.join_server ? `→ ${p.join_server}` : "";
    $("play-fill").style.width = "0";
  }
  btn.disabled = running || busy;
  btn.classList.toggle("running", running);
  btn.classList.toggle("busy", busy && !running);
}

function contentRow(c, i) {
  const icon = c.icon_url ? `<img class="icon" src="${esc(c.icon_url)}" alt="" loading="lazy" />` : c.project_id === "mikraze:hud" ? '<div class="icon mk"><span class="mark"></span></div>' : `<div class="icon">${esc(c.title[0] || "?")}</div>`;
  const badge = c.project_id === "mikraze:hud" ? '<span class="badge perf">⚡ Right Shift menu</span>' : c.auto ? '<span class="badge perf">🔥 Boost</span>' : c.dependency ? '<span class="badge">Library</span>' : c.project_id.startsWith("local:") ? '<span class="badge local">Imported file</span>' : "";
  return `
    <div class="item ${c.enabled ? "" : "off"}" style="--i:${i}">
      ${icon}
      <div class="info"><div class="title">${esc(c.title)}${badge}</div><div class="sub">${esc(c.version_number)} · ${esc(c.file_name)}</div></div>
      <label class="switch" title="${c.enabled ? "Turn off" : "Turn on"}"><input type="checkbox" data-toggle="${c.project_id}" ${c.enabled ? "checked" : ""}/><span></span></label>
      <button class="x" data-remove="${c.project_id}" title="Remove">×</button>
    </div>`;
}

function renderBoostBanner(p) {
  const boosts = p.content.filter((c) => c.auto && c.kind === "mod" && c.project_id !== "mikraze:hud").length;
  const show = boosts === 0;
  $("boost-banner").classList.toggle("hidden", !show);
  if (show) {
    const names = state.perfMods.map(([slug]) => slug.replace(/-/g, " ")).join(", ");
    $("bb-sub").textContent = `Adds Fabric API, ${names}${usesVulkan(p) ? " + Polydium (Vulkan)" : ""}${p.mc_version === "1.21.11" ? " + the Right Shift menu" : ""}. Only versions that work with Minecraft ${p.mc_version} and your other mods are added. Your own mods stay as they are.`;
  }
}

async function addBoosts() {
  const p = profile();
  if (!p || state.busy.has(p.id)) return;
  await withBusy(p.id, async () => {
    const res = await call("reapply_perf", { id: p.id });
    upsertProfile(res.profile);
    const n = res.report.installed.length;
    if (n) FX.burstAt($("play-btn"), 100);
    reportToast(res.report, n ? "Boosts added 🔥" : "Boosts are up to date");
    if (!n && !res.report.skipped.length) toast("Boosts are up to date", "Nothing new to add for this version.");
  }).catch(() => {});
}

function renderContent(p) {
  renderBoostBanner(p);
  renderHealth(p);
  const mods = p.content.filter((c) => c.kind === "mod").sort((a, b) => b.auto - a.auto || a.title.localeCompare(b.title));
  const packs = p.content.filter((c) => c.kind === "resourcepack");
  $("mods-list").innerHTML = mods.length ? mods.map((c, i) => contentRow(c, i)).join("") : '<p class="hint">No mods yet. Find some in Browse Modrinth.</p>';
  $("packs-list").innerHTML = packs.length ? packs.map((c, i) => contentRow(c, i)).join("") : '<p class="hint">No resource packs yet. Find some in Browse Modrinth.</p>';
  const shaders = p.content.filter((c) => c.kind === "shader");
  $("shaders-list").innerHTML = shaders.length ? shaders.map((c, i) => contentRow(c, i)).join("") : '<p class="hint">No shader packs yet. Find some in Browse Modrinth → Shaders.</p>';
}

// Fields you're typing in aren't overwritten when the screen redraws (it redraws often).
const psDirty = new Set();
let psFor = null;
function renderProfileSettings(p) {
  if (psFor !== p.id) { psDirty.clear(); psFor = p.id; }
  if (!psDirty.has("name")) $("ps-name").value = p.name;
  if (!psDirty.has("ram")) showRam(p.ram_mb);
  if (!psDirty.has("renderer")) $("ps-renderer").value = p.renderer;
  if (!psDirty.has("server")) $("ps-server").value = p.join_server || "";
  const hints = [];
  if (!state.vulkan) hints.push("Your GPU/driver doesn't report Vulkan 1.2, so Auto uses OpenGL. Updating your graphics driver may fix that.");
  if (vanillaVulkan(p.mc_version)) hints.push("This version has Vulkan built in. To force OpenGL, also set Video Settings → Graphics API in game.");
  else hints.push("On this version Vulkan comes from the Polydium mod. Shaders (Iris) need OpenGL.");
  $("ps-renderer-hint").textContent = hints.join(" ");
}

function setProgress(p) {
  if (!p) { $("play-fill").style.width = "0"; if (profile()) renderPlay(profile()); return; }
  $("play-sub").textContent = p.total > 1 ? `${p.stage} · ${Math.round((p.done / p.total) * 100)}%` : p.stage;
  $("play-fill").style.width = p.total ? `${Math.round((p.done / p.total) * 100)}%` : "0%";
}

/** Iris (shaders) only works on OpenGL: offer to switch a Vulkan profile. */
async function offerOpenGl(p) {
  if (!usesVulkan(p)) return;
  const extra = vanillaVulkan(p.mc_version) ? " In game, also set Video Settings → Graphics API to OpenGL." : "";
  const yes = await ask("Switch to OpenGL?", `Shaders run through Iris, which needs OpenGL. "${p.name}" is set to use Vulkan. Switch this profile to OpenGL? You can change it back in Profile settings.${extra}`, "Switch to OpenGL");
  if (!yes) return;
  try {
    const res = await call("update_profile", { id: p.id, name: null, ramMb: null, renderer: "opengl", joinServer: null });
    upsertProfile(res.profile);
    renderProfile();
    toast("Switched to OpenGL", "Shaders will work on this profile now.");
  } catch {}
}

// ---------- browse ----------
let searchTimer = null;
async function runSearch(append = false) {
  const p = profile();
  if (!p) return;
  if (!append) state.browse.offset = 0;
  const tab = state.browse.kind;
  const perfTab = tab === "performance";
  const kind = perfTab ? "mod" : tab;
  const seq = (state.browse.seq = (state.browse.seq || 0) + 1);
  let res;
  try {
    res = await call(
      "search",
      { profileId: p.id, kind, query: state.browse.q, offset: state.browse.offset, category: perfTab ? "optimization" : null },
      { quiet: true }
    );
  } catch (e) {
    $("browse-results").innerHTML = `<p class="hint">Couldn't reach Modrinth: ${esc(e)}</p>`;
    return;
  }
  if (seq !== state.browse.seq) return; // a newer search (tab switch / typing) already started
  state.browse.total = res.total_hits;
  $("browse-hint").innerHTML = perfTab
    ? `<b>${fmtNum(res.total_hits)}</b> performance mods on Modrinth for Minecraft ${esc(p.mc_version)} (Fabric). <span class="boost-tag">BOOST</span> = in Mikraze's boost set. Anything that clashes with this profile gets refused with the reason.`
    : kind === "shader"
    ? `<b>${fmtNum(res.total_hits)}</b> shader packs for Minecraft ${esc(p.mc_version)}. Your first pack also adds <b>Iris</b> (the shader mod). Shaders need OpenGL${usesVulkan(p) ? " — this profile uses Vulkan, so Mikraze offers to switch it when you install one" : ""}.`
    : `Showing ${kind === "mod" ? "Fabric mods" : "resource packs"} for Minecraft ${esc(p.mc_version)}.`;
  const boostSlugs = new Set((state.perfMods || []).map((m) => m[0]).concat(["polydium"]));
  const installed = new Set(p.content.map((c) => c.project_id));
  const html = res.hits
    .map((h, i) => {
      const icon = h.icon_url ? `<img class="icon" src="${esc(h.icon_url)}" alt="" loading="lazy" />` : `<div class="icon">${esc(h.title[0] || "?")}</div>`;
      const has = installed.has(h.project_id);
      return `
      <div class="card" style="--i:${i}">
        ${icon}
        <div class="info">
          <div class="title">${esc(h.title)}${boostSlugs.has(h.slug) ? ' <span class="boost-tag">BOOST</span>' : ""}</div>
          <div class="desc">${esc(h.description)}</div>
          <div class="sub">by ${esc(h.author)} · ${fmtNum(h.downloads)} downloads</div>
        </div>
        <button class="btn small ${has ? "done" : "hot"}" data-install="${h.project_id}" ${has ? "disabled" : ""}>${has ? "✓ Installed" : "Install"}</button>
      </div>`;
    })
    .join("");
  if (append) $("browse-results").insertAdjacentHTML("beforeend", html);
  else $("browse-results").innerHTML = html || '<p class="hint">Nothing found.</p>';
  state.browse.offset += res.hits.length;
  $("browse-more").classList.toggle("hidden", state.browse.offset >= state.browse.total);
}

// ---------- actions ----------
function selectProfile(id) {
  state.current = id;
  state.view = "profile";
  renderProfile();
  if (!$("tab-browse").classList.contains("hidden")) runSearch();
}

function showTab(name) {
  document.querySelectorAll("#tabs button").forEach((b) => b.classList.toggle("active", b.dataset.tab === name));
  FX.moveGlow($("tab-glow"), document.querySelector("#tabs button.active"));
  ["mods", "packs", "browse", "log", "psettings"].forEach((t) => $(`tab-${t}`).classList.toggle("hidden", t !== name));
  if (name === "browse") { runSearch(); requestAnimationFrame(() => FX.moveGlow($("seg-glow"), document.querySelector("#browse-kind button.active"))); }
  if (name === "log") $("log").scrollTop = $("log").scrollHeight;
}

async function withBusy(id, fn) {
  state.busy.add(id);
  renderProfile();
  try {
    return await fn();
  } finally {
    state.busy.delete(id);
    setProgress(null);
    renderProfile();
  }
}

async function loadVersions() {
  const sel = $("np-version");
  sel.innerHTML = "<option>Loading…</option>";
  try {
    const list = await call("game_versions", { snapshots: $("np-snapshots").checked }, { quiet: true });
    sel.innerHTML = list.map((v) => `<option>${esc(v)}</option>`).join("");
  } catch (e) {
    sel.innerHTML = "<option value=''>Couldn't load versions (offline?)</option>";
  }
}

function openNewProfile() {
  $("np-name").value = "";
  $("np-renderer").value = "auto";
  // On this PC: the memory that suits it (unless tuning is off).
  const npRam = state.pc && state.settings.adapt_to_pc !== false ? state.pc.recommend.ram_mb : state.settings.default_ram_mb;
  $("np-ram").value = npRam;
  $("np-ram-val").textContent = mb(npRam);
  $("np-ram-hint").textContent = state.pc && state.settings.adapt_to_pc !== false ? `Picked for this PC (${state.pc.tier_label}, ${gbText(state.pc.specs.ram_mb)} RAM). Video settings are tuned too.` : "";
  FX.paintRange($("np-ram"));
  $("np-perf").textContent = "Auto-added: Fabric API, " + state.perfMods.map(([slug]) => slug).join(", ") + " + Polydium when using Vulkan. Anything without a build for your version is skipped.";
  $("dlg-new").showModal();
  loadVersions();
}

async function createProfile() {
  const mcVersion = $("np-version").value;
  if (!mcVersion) return;
  const args = { name: $("np-name").value, mcVersion, renderer: $("np-renderer").value, ramMb: Number($("np-ram").value) };
  const tempId = "creating";
  state.busy.add(tempId);
  toast(`Creating ${args.name || mcVersion}…`, "Setting up Fabric and performance mods.");
  try {
    const res = await call("create_profile", args);
    upsertProfile(res.profile);
    state.current = res.profile.id;
    state.view = "profile";
    renderProfile();
    requestAnimationFrame(() => FX.moveGlow($("tab-glow"), document.querySelector("#tabs button.active")));
    FX.burstAt($("play-btn"), 90);
    reportToast(res.report, "Profile ignited");
  } finally {
    state.busy.delete(tempId);
    setProgress(null);
  }
}

async function launch(join = null, p = profile()) {
  if (!p) return;
  const via = playVia();
  if (via === "direct" && !state.accounts.some((a) => a.active)) {
    toast("Add an account first", "Top right: add an offline account, or set up Prism in Settings → Online play.", true);
    return;
  }
  state.log[p.id] = [];
  FX.burstAt($("play-btn"), 120);
  const res = await withBusy(p.id, () => call("launch_game", { profileId: p.id, join }));
  if (res?.via === "prism") toast("Starting through Prism 🔥", `Playing online as ${res.account || "your Prism account"}. The game log is in Prism.`);
  return res;
}

async function startMicrosoftLogin() {
  $("account-menu").classList.add("hidden");
  if (!state.settings.client_id) {
    toast("Add your Azure client ID first", "Settings → Azure client ID. See the README for how to get one.", true);
    openSettings();
    return;
  }
  const body = $("login-body");
  body.innerHTML = "<p>Getting a code…</p>";
  $("dlg-login").showModal();
  try {
    const code = await call("login_start", {}, { quiet: true });
    body.innerHTML = `
      <p>A Microsoft page opened in your browser. Enter this code there:</p>
      <div class="code-box">${esc(code.user_code)}</div>
      <p class="hint">Page didn't open? Go to <code>${esc(code.verification_uri)}</code></p>
      <p class="hint">Waiting for you to finish signing in…</p>`;
    state.accounts = await call("login_finish", { code }, { quiet: true });
    renderAccount();
    $("dlg-login").close();
    toast("Signed in", state.accounts.find((a) => a.active)?.name || "");
  } catch (e) {
    body.innerHTML = `<p>Sign-in failed:</p><p class="hint">${esc(e)}</p>`;
  }
}

function openSettings() {
  const s = state.settings;
  $("st-client").value = s.client_id;
  $("st-ram").value = s.default_ram_mb;
  $("st-ram-val").textContent = mb(s.default_ram_mb);
  FX.paintRange($("st-ram"));
  document.querySelectorAll('input[name="fx"]').forEach((r) => (r.checked = r.value === FX.level()));
  $("st-adapt").checked = s.adapt_to_pc !== false;
  renderPcCard();
  if (!state.pc) loadPc().then(renderPcCard);
  document.querySelectorAll('input[name="lmode"]').forEach((r) => (r.checked = r.value === (s.launch_mode || "auto")));
  $("st-prism").value = s.prism_exe || "";
  renderPrismStatus();
  document.querySelectorAll('input[name="after"]').forEach((r) => (r.checked = r.value === s.after_launch));
  $("st-java").value = s.java_override;
  $("st-jvm").value = s.extra_jvm_args;
  $("dlg-settings").showModal();
}

async function saveSettings() {
  const settings = {
    client_id: $("st-client").value.trim(),
    default_ram_mb: Number($("st-ram").value),
    after_launch: document.querySelector('input[name="after"]:checked')?.value || "hide",
    java_override: $("st-java").value.trim(),
    extra_jvm_args: $("st-jvm").value.trim(),
    launch_mode: document.querySelector('input[name="lmode"]:checked')?.value || "auto",
    prism_exe: $("st-prism").value.trim(),
    prism_account: $("st-prism-acc").value,
    // Keep the account switcher's choice; picking another Prism account here also selects it.
    account_source: $("st-prism-acc").value && $("st-prism-acc").value !== state.settings?.prism_account ? "prism" : state.settings?.account_source || "auto",
  };
  settings.adapt_to_pc = $("st-adapt").checked;
  const fx = document.querySelector('input[name="fx"]:checked')?.value || "full";
  if (fx !== FX.level()) { try { localStorage.setItem("mikraze-fx-user", "1"); } catch {} }
  FX.setLevel(fx);
  await call("save_settings", { settings });
  state.settings = settings;
  state.prism = await call("prism_status", { exe: null }, { quiet: true }).catch(() => state.prism);
  renderAccount();
  if (profile()) renderPlay(profile());
  toast("Settings saved");
}

// ---------- activation ----------
function renderActivation(a) {
  state.activation = a;
  $("lock").classList.toggle("hidden", !a.required || a.activated);
  $("lock-reason").textContent = a.message || "";
  $("lock-reason").classList.toggle("hidden", !a.message);
  $("st-device").textContent = a.device_id;
  $("st-activation").textContent = !a.required
    ? ""
    : a.owner
    ? "· owner"
    : a.activated
    ? `· activated${a.name ? " for " + a.name : ""}${a.code ? " (" + a.code + ")" : ""}${a.offline ? ` · offline, ${a.offline_days_left} day(s) left` : ""}`
    : "· not activated";
  $("st-testers").classList.toggle("hidden", !a.owner);
}

/** Shows a new activation state; tells the tester when they just got locked out. */
function applyActivation(now) {
  const was = state.activation;
  renderActivation(now);
  if (was?.activated && !now.activated) {
    document.querySelectorAll("dialog[open]").forEach((d) => d.close());
    toast("Mikraze is locked", now.message || "Your invite code is no longer active.", true);
  } else if (now.offline && now.offline_days_left <= 2 && !was?.offline) {
    toast("Can't reach the Mikraze server", `Mikraze keeps working offline for ${now.offline_days_left} more day(s).`);
  }
}

/** Asks the code server whether this PC's code is still on (on start and when the window gets focus). */
let lastRecheck = 0;
async function recheckActivation() {
  const a = state.activation;
  if (!a || !a.required || a.owner || !a.code || Date.now() - lastRecheck < 15000) return;
  lastRecheck = Date.now();
  try {
    applyActivation(await call("activation_check", {}, { quiet: true }));
  } catch {}
}

// ---------- invite codes (owner) ----------
const ago = (ms) => {
  if (!ms) return "never";
  const s = Math.max(0, (Date.now() - ms) / 1000);
  if (s < 90) return "just now";
  if (s < 5400) return `${Math.round(s / 60)} min ago`;
  if (s < 129600) return `${Math.round(s / 3600)} h ago`;
  return `${Math.round(s / 86400)} days ago`;
};

async function codesAdmin(action, body) {
  return call("codes_admin", { action, body: body || {} }, { quiet: true });
}

async function loadCodes() {
  $("cd-status").textContent = "Loading…";
  try {
    const r = await codesAdmin("list");
    state.codes = r.codes || [];
    $("cd-status").textContent = state.codes.length ? `${state.codes.length} code(s) · ${state.codes.filter((c) => c.device && !c.revoked).length} in use` : "";
    renderCodes();
  } catch (e) {
    $("cd-status").textContent = "Couldn't reach the code server: " + e;
  }
}

function renderCodes() {
  const list = $("cd-list");
  if (!state.codes.length) {
    list.innerHTML = `<div class="cd-empty">No codes yet. Type a name above and press <b>Create code</b>.</div>`;
    return;
  }
  list.innerHTML = state.codes
    .map((c) => {
      const st = c.revoked
        ? `<b class="offc">Turned off</b>`
        : c.device
        ? `<b class="on">In use</b> · on PC ${esc(c.device.slice(0, 9))}…<br>${Date.now() - (c.last_seen || 0) < 12 * 60000 ? '<b class="on">● Online now</b>' : "Last online " + ago(c.last_seen)}${c.version ? " · v" + esc(c.version) : ""}`
        : `<b class="wait">Not used yet</b> · made ${ago(c.created)}`;
      const acts = [
        c.revoked ? `<button class="btn small" data-act="restore">Turn on</button>` : `<button class="btn small" data-act="revoke">Turn off</button>`,
        c.device ? `<button class="btn ghost small" data-act="reset" title="Let this code be used on a different PC">New PC</button>` : "",
        `<button class="btn ghost small" data-act="delete" title="Delete this code">🗑</button>`,
      ].join("");
      return `<div class="cd-row ${c.revoked ? "off" : ""}" data-code="${esc(c.code)}">
        <span class="who">${esc(c.name)}</span>
        <span class="code" title="Click to copy">${esc(c.code)}</span>
        <span class="state">${st}</span>
        <span class="acts">${acts}</span>
      </div>`;
    })
    .join("");
}

/** Themed yes/no question that waits for the answer. */
function ask(title, text, yes = "Yes") {
  const dlg = $("dlg-ask");
  $("ask-title").textContent = title;
  $("ask-text").textContent = text;
  $("ask-yes").textContent = yes;
  dlg.returnValue = "";
  dlg.showModal();
  return new Promise((resolve) => dlg.addEventListener("close", () => resolve(dlg.returnValue === "yes"), { once: true }));
}

async function codeAction(code, act) {
  const c = state.codes.find((x) => x.code === code);
  const name = c ? c.name : code;
  const q = {
    revoke: ["Turn off this code?", `${name}'s Mikraze locks within about a minute (or the next time it starts, if it's closed). You can turn it back on later.`, "Turn off"],
    reset: ["Move to a new PC?", `${name}'s code gets freed so it can be activated on a different PC. The PC that has it now gets locked out.`, "Free the code"],
    delete: ["Delete this code?", `${name}'s Mikraze locks and the code is gone for good.`, "Delete"],
  }[act];
  if (q && !(await ask(...q))) return;
  try {
    await codesAdmin(act, { code });
    toast({ revoke: "Code turned off", restore: "Code turned back on", reset: "Code freed for a new PC", delete: "Code deleted" }[act], name);
    await loadCodes();
  } catch (e) {
    toast("That didn't work", String(e), true);
  }
}

async function createCode() {
  const name = $("cd-name").value.trim();
  if (!name) return $("cd-name").focus();
  $("cd-create").disabled = true;
  try {
    const r = await codesAdmin("create", { name });
    $("cd-name").value = "";
    $("cd-fresh-name").textContent = r.name;
    $("cd-fresh-code").textContent = r.code;
    $("cd-fresh").classList.remove("hidden");
    const box = $("cd-fresh").getBoundingClientRect();
    FX.burst(box.left + box.width / 2, box.top + box.height / 2, 70);
    await loadCodes();
  } catch (e) {
    toast("Couldn't make a code", String(e), true);
  } finally {
    $("cd-create").disabled = false;
  }
}

function openCodes() {
  $("dlg-settings")?.close?.();
  $("cd-fresh").classList.add("hidden");
  $("dlg-codes").showModal();
  state.codes = state.codes || [];
  renderCodes();
  loadCodes();
}

async function copyText(text, btn) {
  try {
    await navigator.clipboard.writeText(text);
    const old = btn.textContent;
    btn.textContent = "Copied ✓";
    setTimeout(() => (btn.textContent = old), 1500);
  } catch {
    toast("Couldn't copy", "Select the text and press Ctrl+C.", true);
  }
}

async function tryActivate() {
  const code = $("lock-code").value.trim();
  const err = $("lock-error");
  if (!code) return $("lock-code").focus();
  $("lock-go").disabled = true;
  try {
    const a = await call("activate", { code }, { quiet: true });
    err.classList.add("hidden");
    FX.burst(window.innerWidth / 2, window.innerHeight / 2, 160);
    $("lock").classList.add("unlocking");
    setTimeout(() => { $("lock").classList.remove("unlocking"); renderActivation(a); }, 650);
    toast(`Welcome${a.name ? ", " + a.name : ""} 🔥`, "Mikraze is activated on this PC.");
  } catch (e) {
    err.textContent = String(e);
    err.classList.remove("hidden");
    const card = document.querySelector(".lock-card");
    card.classList.remove("shake");
    void card.offsetWidth;
    card.classList.add("shake");
  } finally {
    $("lock-go").disabled = false;
  }
}

// ---------- self-update ----------
// Checks on start, every 10 minutes and when you come back to the window, so a new version
// shows up without restarting Mikraze. "Update now" installs it and restarts by itself.
let lastUpdateCheck = 0, updateReady = null;
async function checkForUpdate(manual = false) {
  const btn = $("upd-check");
  if (!manual && (updateReady || Date.now() - lastUpdateCheck < 60_000)) return;
  lastUpdateCheck = Date.now();
  if (manual) { btn.classList.remove("ok"); btn.classList.add("busy"); btn.querySelector("span").textContent = "Checking…"; }
  let info;
  try {
    info = await call("check_update", {}, { quiet: true });
  } catch (e) {
    if (manual) {
      $("st-update-status").textContent = "· couldn't check (offline?)";
      btn.classList.remove("busy"); btn.querySelector("span").textContent = "Check for updates";
      toast("Couldn't check for updates", "Are you online? Try again in a moment.", true);
    }
    return;
  }
  btn.classList.remove("busy");
  if (info?.configured && info.available) {
    updateReady = info.version;
    btn.classList.add("has");
    btn.querySelector("span").textContent = `Update to v${info.version}`;
    btn.title = "A new version is ready: click to install (Mikraze restarts by itself)";
  } else if (manual) {
    btn.classList.add("ok");
    btn.querySelector("span").textContent = info?.configured ? "Up to date ✓" : "Updates off (dev build)";
    setTimeout(() => { btn.classList.remove("ok"); if (!updateReady) btn.querySelector("span").textContent = "Check for updates"; }, 4000);
  }
  if (!info || !info.configured) {
    if (manual) $("st-update-status").textContent = "· in-app updates aren't set up for this build";
    return;
  }
  if (info.available) {
    $("ub-text").innerHTML = `Mikraze <b>v${esc(info.version)}</b> is out`;
    $("update-bar").classList.remove("hidden");
    $("update-bar").title = info.notes || "";
    if (manual) $("st-update-status").textContent = `· v${info.version} available`;
  } else if (manual) {
    $("st-update-status").textContent = "· you're on the latest version ✓";
  }
}

async function installUpdate() {
  if (state.running.size && !(await ask("Update now?", "Minecraft is running. Mikraze closes for a few seconds to install the update and then reopens. The game keeps running, but its log in Mikraze stops for this session. Update now?", "Update now"))) return;
  $("update-bar").classList.remove("hidden");
  $("upd-check").classList.add("busy");
  $("upd-check").querySelector("span").textContent = "Updating…";
  const btn = $("ub-btn");
  btn.disabled = true;
  btn.textContent = "Downloading…";
  $("ub-progress").classList.remove("hidden");
  try {
    await call("install_update", {}, { quiet: true });
  } catch (e) {
    btn.disabled = false;
    btn.textContent = "Try again";
    $("ub-progress").classList.add("hidden");
    toast("Update failed", String(e), true);
  }
}

// ---------- prism ----------
function renderPrismStatus() {
  const p = state.prism;
  const box = $("prism-status");
  if (!p) {
    box.className = "prism-status warn";
    box.innerHTML = `<b>Prism Launcher not found.</b> Install it from <code>prismlauncher.org</code>, log in once with your Microsoft account, then come back. Installed somewhere unusual? Use Browse below.`;
  } else if (!p.accounts.length) {
    box.className = "prism-status warn";
    box.innerHTML = `<b>Prism found, but no account yet.</b> Open Prism → Accounts → Add Microsoft, then reopen Settings.`;
  } else {
    box.className = "prism-status ok";
    box.innerHTML = `<b>Prism ready 🔥</b> Logged in as ${p.accounts.map(esc).join(", ")}. Mikraze profiles show up in Prism's "Mikraze" group; edit them here, not there.`;
  }
  const sel = $("st-prism-acc");
  const pick = prismAccount();
  sel.innerHTML = p && p.accounts.length ? p.accounts.map((a) => `<option ${a === pick ? "selected" : ""}>${esc(a)}</option>`).join("") : "<option value=''>-</option>";
  sel.disabled = !(p && p.accounts.length);
}

// ---------- replays ----------
const fmtDur = (s) => (s == null ? "" : s >= 3600 ? `${Math.floor(s / 3600)}:${String(Math.floor((s % 3600) / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}` : `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`);
const fmtSize = (b) => (b >= 1 << 30 ? `${(b / (1 << 30)).toFixed(1)} GB` : `${Math.max(0.1, b / (1 << 20)).toFixed(1)} MB`);
const fmtDate = (t) => (t ? new Date(t * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" }) : "");

function openReplays() {
  state.view = "replays";
  renderSidebar();
  requestAnimationFrame(() => FX.moveGlow($("rp-glow"), document.querySelector("#rp-kind button.active")));
  loadReplays();
}

async function loadVideos() {
  try {
    state.videos = await call("list_videos", { includeExternal: $("rp-external").checked }, { quiet: true });
  } catch { state.videos = []; }
  if (state.rp.kind === "videos") renderReplays();
}

async function loadReplays() {
  loadVideos();
  $("rp-count").textContent = "Looking for recordings…";
  $("rp-grid").innerHTML = Array.from({ length: 6 }, (_, i) => `<div class="rcard" style="--i:${i}"><div class="thumb loading"><div class="thumb-ph"><span>🎬</span></div></div><div class="rinfo"><div class="rname">&nbsp;</div><div class="rsub">&nbsp;</div></div></div>`).join("");
  try {
    state.replays = await call("list_replays", { includeExternal: $("rp-external").checked }, { quiet: true });
  } catch (e) {
    $("rp-grid").innerHTML = `<div class="rp-empty">Couldn't read replays: ${esc(e)}</div>`;
    return;
  }
  const n = state.replays.length;
  $("replay-count").textContent = n;
  $("replay-count").classList.toggle("hidden", !n);
  renderReplays();
}

// The "where" filter lists the places that have something in the current tab.
function fillSources(items) {
  const sources = [...new Set(items.map((r) => r.source))];
  const sel = $("rp-source");
  if (!sources.includes(state.rp.source)) state.rp.source = "";
  sel.innerHTML = `<option value="">Everywhere</option>` + sources.map((x) => `<option ${x === state.rp.source ? "selected" : ""}>${esc(x)}</option>`).join("");
}

function renderVideos() {
  fillSources(state.videos || []);
  const q = state.rp.q.trim().toLowerCase();
  const all = state.videos || [];
  const list = all.filter((v) => (!state.rp.source || v.source === state.rp.source) && (!q || `${v.name} ${v.file_name} ${v.source}`.toLowerCase().includes(q)));
  $("rp-count").textContent = `${all.length} video${all.length === 1 ? "" : "s"} · exported from Flashback / ReplayMod`;
  if (!list.length) {
    $("rp-grid").innerHTML = `<div class="rp-empty"><span class="big">▶</span>${all.length ? "No videos match that." : "No videos yet. Recordings aren't videos: open one in its editor (click a recording), then <b>Export</b> in Flashback or <b>Render</b> in ReplayMod. The video shows up here.<br><br>Saved them somewhere else? Use <b>＋ Video folder</b>."}</div>`;
    return;
  }
  $("rp-grid").innerHTML = list.map((v, i) => `
      <div class="rcard vcard" style="--i:${i}" data-video="${esc(v.path)}">
        <div class="thumb loading">
          <div class="thumb-ph"><span>▶</span></div>
          <video muted preload="none" data-src="${esc(v.url)}#t=1"></video>
          <span class="kind video">Video</span>
          <span class="dur" data-vdur></span>
          <span class="play-ico">▶</span>
          <div class="thumb-actions">
            <button data-vreveal title="Show in folder">📂</button>
            ${v.profile_id ? '<button data-vdelete class="del" title="Delete">🗑</button>' : ""}
          </div>
        </div>
        <div class="rinfo">
          <div class="rname" title="${esc(v.file_name)}">${esc(v.name)}</div>
          <div class="rsub">${esc(v.source)}</div>
          <div class="rsub2">${[fmtDate(v.modified), fmtSize(v.size)].filter(Boolean).map(esc).join(" · ")}</div>
        </div>
      </div>`).join("");
  // Preview frames load as cards scroll into view.
  const io = new IntersectionObserver((entries) => {
    for (const e of entries) {
      if (!e.isIntersecting) continue;
      io.unobserve(e.target);
      const vid = e.target.querySelector("video");
      vid.preload = "metadata";
      vid.src = vid.dataset.src;
      vid.addEventListener("loadeddata", () => { vid.classList.add("ready"); e.target.querySelector(".thumb").classList.remove("loading"); }, { once: true });
      vid.addEventListener("loadedmetadata", () => { if (isFinite(vid.duration)) e.target.querySelector("[data-vdur]").textContent = fmtDur(Math.round(vid.duration)); }, { once: true });
      vid.addEventListener("error", () => e.target.querySelector(".thumb").classList.remove("loading"), { once: true });
    }
  }, { root: $("replays-view"), rootMargin: "200px" });
  document.querySelectorAll("#rp-grid .vcard").forEach((c) => io.observe(c));
}

let vpVideo = null;
function openVideo(v) {
  vpVideo = v;
  const el = $("vp-video");
  $("vp-name").textContent = v.name;
  $("vp-source").textContent = v.source;
  $("vp-meta").textContent = [fmtDate(v.modified), fmtSize(v.size), v.file_name].filter(Boolean).join(" · ");
  $("vp-err").classList.add("hidden");
  el.classList.remove("hidden");
  el.playbackRate = 1;
  $("vp-speed").textContent = "1×";
  el.src = v.url;
  $("dlg-video").showModal();
  el.focus();
  el.play().catch(() => {});
}
function closeVideo() {
  const el = $("vp-video");
  el.pause();
  el.removeAttribute("src");
  el.load();
  if ($("dlg-video").open) $("dlg-video").close();
}

function renderReplays() {
  if (state.rp.kind === "videos") return renderVideos();
  fillSources(state.replays);
  const q = state.rp.q.trim().toLowerCase();
  const list = state.replays.filter(
    (r) =>
      (state.rp.kind === "all" || r.kind === state.rp.kind) &&
      (!state.rp.source || r.source === state.rp.source) &&
      (!q || `${r.name} ${r.world || ""} ${r.file_name}`.toLowerCase().includes(q)),
  );
  const fb = state.replays.filter((r) => r.kind === "flashback").length;
  $("rp-count").textContent = `${state.replays.length} recordings · ${fb} Flashback · ${state.replays.length - fb} ReplayMod`;
  if (!list.length) {
    $("rp-grid").innerHTML = `<div class="rp-empty"><span class="big">🎬</span>${state.replays.length ? "No replays match that." : "No replays yet. Record some with Flashback or ReplayMod and they'll show up here."}</div>`;
    return;
  }
  $("rp-grid").innerHTML = list
    .map((r, i) => {
      const sub = [r.source, r.world].filter(Boolean).map(esc).join(" · ");
      const sub2 = [fmtDate(r.modified), fmtSize(r.size), r.mc_version].filter(Boolean).map(esc).join(" · ");
      return `
      <div class="rcard" style="--i:${i}" data-path="${esc(r.path)}">
        <div class="thumb loading">
          <div class="thumb-ph"><span>🎬</span></div>
          <img alt="" />
          <span class="kind ${r.kind}">${r.kind === "flashback" ? "Flashback" : "ReplayMod"}</span>
          ${r.duration_secs != null ? `<span class="dur">${fmtDur(r.duration_secs)}</span>` : ""}
          <span class="play-ico">▶</span>
          <div class="thumb-actions">
            <button data-reveal title="Show in folder">📂</button>
            ${r.profile_id ? '<button data-delete class="del" title="Delete">🗑</button>' : ""}
          </div>
        </div>
        <div class="rinfo">
          <div class="rname" title="${esc(r.file_name)}">${esc(r.name)}</div>
          <div class="rsub">${sub}</div>
          <div class="rsub2">${sub2}</div>
        </div>
      </div>`;
    })
    .join("");
  loadThumbs();
}

// Thumbnails load as cards scroll into view, 4 at a time.
let thumbObserver = null;
const thumbQueue = [];
let thumbActive = 0;
function loadThumbs() {
  thumbObserver?.disconnect();
  thumbObserver = new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        if (!e.isIntersecting) continue;
        thumbObserver.unobserve(e.target);
        thumbQueue.push(e.target);
      }
      pumpThumbs();
    },
    { root: $("replays-view"), rootMargin: "300px" },
  );
  document.querySelectorAll("#rp-grid .rcard[data-path]").forEach((c) => thumbObserver.observe(c));
}
function pumpThumbs() {
  while (thumbActive < 4 && thumbQueue.length) {
    const card = thumbQueue.shift();
    thumbActive++;
    call("replay_thumb", { path: card.dataset.path }, { quiet: true })
      .then((url) => {
        const box = card.querySelector(".thumb");
        box.classList.remove("loading");
        if (!url) return;
        const img = box.querySelector("img");
        img.onload = () => img.classList.add("ready");
        img.src = url;
      })
      .catch(() => card.querySelector(".thumb")?.classList.remove("loading"))
      .finally(() => {
        thumbActive--;
        pumpThumbs();
      });
  }
}

// ---------- replay viewer ----------
let viewing = null;
function openReplayDialog(r, thumbUrl) {
  viewing = r;
  const isFb = r.kind === "flashback";
  $("rv-name").textContent = r.name;
  $("rv-source").textContent = r.source;
  $("rv-kind").className = `kind ${r.kind}`;
  $("rv-kind").textContent = isFb ? "Flashback" : "ReplayMod";
  $("rv-dur").textContent = r.duration_secs != null ? fmtDur(r.duration_secs) : "";
  $("rv-dur").classList.toggle("hidden", r.duration_secs == null);
  const rows = [
    ["World / server", r.world],
    ["Minecraft", r.mc_version],
    ["Length", r.duration_secs != null ? fmtDur(r.duration_secs) : null],
    ["Recorded", fmtDate(r.modified)],
    ["Size", fmtSize(r.size)],
    ["File", r.file_name],
  ].filter(([, v]) => v);
  $("rv-grid").innerHTML = rows.map(([k, v]) => `<div class="k">${esc(k)}</div><div class="v">${esc(v)}</div>`).join("");
  $("rv-open").textContent = `🎬 Open in ${isFb ? "Flashback" : "ReplayMod"} editor`;
  $("rv-open").disabled = false;
  $("rv-delete").classList.toggle("hidden", !r.profile_id);
  $("rv-status").classList.add("hidden");
  $("rv-note").textContent = `${isFb ? "Flashback" : "ReplayMod"}'s editor runs inside Minecraft. Mikraze starts the game and opens this replay straight in the editor: no menus to click through.`;
  const img = $("rv-img");
  img.classList.remove("ready");
  img.removeAttribute("src");
  const show = (url) => { if (!url || viewing !== r) return; img.onload = () => img.classList.add("ready"); img.src = url; };
  if (thumbUrl) show(thumbUrl);
  else call("replay_thumb", { path: r.path }, { quiet: true }).then(show).catch(() => {});
  $("dlg-replay").showModal();
}

function replayStatus(text) {
  $("rv-status").classList.toggle("hidden", !text);
  $("rv-status-text").textContent = text || "";
}

async function openInEditor() {
  const r = viewing;
  if (!r) return;
  const modName = r.kind === "flashback" ? "Flashback" : "ReplayMod";
  $("rv-open").disabled = true;
  replayStatus("Getting the right profile ready…");
  let prep;
  try {
    prep = await call("prepare_replay", { path: r.path }, { quiet: true });
  } catch (e) {
    replayStatus(null);
    $("rv-open").disabled = false;
    toast("Can't open this replay yet", String(e), true);
    return;
  }
  if (prep.installed_mod) toast(`Added ${prep.installed_mod} to ${prep.profile_name}`, "It's needed to edit replays.");
  replayStatus(`Starting Minecraft (${prep.profile_name})…`);
  state.current = prep.profile_id;
  const res = await withBusy(prep.profile_id, () => call("launch_game", { profileId: prep.profile_id }, { quiet: true })).catch((e) => {
    replayStatus(null);
    $("rv-open").disabled = false;
    toast("Couldn't start the game", String(e), true);
    return null;
  });
  if (!res) return;
  $("dlg-replay").close();
  FX.burst(window.innerWidth / 2, window.innerHeight / 2, 110);
  toast(
    prep.auto_open ? `Opening "${r.name}" 🎬` : "Game starting",
    prep.auto_open ? `It loads straight into the ${modName} editor once Minecraft has started.` : `This version can't auto-open replays yet: open ${modName}'s replay list on the title screen and pick "${r.name}".`,
  );
}

// ---------- import ----------
let importSources = [];
async function openImport() {
  $("imp-step1").classList.remove("hidden");
  $("imp-step2").classList.add("hidden");
  $("imp-status").textContent = "Scanning your PC for Minecraft launchers…";
  $("imp-list").innerHTML = "";
  $("imp-go").disabled = true;
  $("dlg-import").showModal();
  if (!state.versions) state.versions = await call("game_versions", { snapshots: false }, { quiet: true }).catch(() => []);
  try {
    importSources = await call("scan_imports", {}, { quiet: true });
  } catch (e) {
    importSources = [];
  }
  renderImportList();
}

function renderImportList() {
  const n = importSources.length;
  $("imp-status").textContent = n
    ? `Found ${n} instance${n === 1 ? "" : "s"}. Tick the ones to bring over.`
    : "Nothing found automatically. Use Browse folder to pick a launcher or instance folder.";
  const versions = state.versions || [];
  $("imp-list").innerHTML = importSources
    .map((s, i) => {
      const c = s.counts;
      const chips = [
        c.has_settings && "⚙ settings",
        c.mods && `${c.mods} mods`,
        c.resourcepacks && `${c.resourcepacks} packs`,
        c.shaderpacks && `${c.shaderpacks} shaders`,
        c.worlds && `${c.worlds} worlds`,
        c.replays && `🎬 ${c.replays} replays`,
        c.screenshots && `${c.screenshots} screenshots`,
      ].filter(Boolean);
      const known = s.mc_version && versions.includes(s.mc_version);
      const pick = known ? s.mc_version : versions[0] || "";
      const opts = versions.map((v) => `<option ${v === pick ? "selected" : ""}>${esc(v)}</option>`).join("");
      const warn = !s.mc_version
        ? "Version not detected: pick it"
        : !known
          ? `${esc(s.mc_version)} isn't supported by Fabric: pick another`
          : s.loader && !["fabric", "quilt"].includes(s.loader)
            ? `Was ${esc(s.loader)}: mods are re-downloaded as Fabric versions where they exist`
            : "";
      return `
      <label class="imp-row" style="--i:${i}" data-id="${s.id}">
        <input type="checkbox" data-pick="${s.id}" />
        <div>
          <div class="imp-launcher">${esc(s.launcher)}</div>
          <div class="imp-name">${esc(s.name)}</div>
          <div class="imp-chips">${chips.map((x) => `<span>${x}</span>`).join("") || "<span>empty</span>"}</div>
          ${warn ? `<div class="imp-warn">${warn}</div>` : ""}
        </div>
        <select data-ver="${s.id}">${opts}</select>
      </label>`;
    })
    .join("");
  updateImportButton();
}

function updateImportButton() {
  const picked = document.querySelectorAll("[data-pick]:checked").length;
  $("imp-go").disabled = !picked;
  $("imp-go").textContent = picked ? `Import ${picked} 🔥` : "Import";
  document.querySelectorAll(".imp-row").forEach((r) => r.classList.toggle("on", r.querySelector("[data-pick]").checked));
}

async function runImports() {
  const picks = [...document.querySelectorAll("[data-pick]:checked")].map((c) => importSources.find((s) => s.id === c.dataset.pick));
  const flags = {};
  document.querySelectorAll("[data-opt]").forEach((c) => (flags[c.dataset.opt] = c.checked));
  const versions = {};
  document.querySelectorAll("[data-ver]").forEach((sel) => (versions[sel.dataset.ver] = sel.value));
  $("imp-step1").classList.add("hidden");
  $("imp-step2").classList.remove("hidden");
  $("imp-done").disabled = true;
  $("imp-progress").innerHTML = picks
    .map((s, i) => `
      <div class="imp-prog" id="ip-${s.id}" style="--i:${i}">
        <div class="top"><b>${esc(s.name)}</b><span class="stage">Waiting…</span></div>
        <div class="bar"><div></div></div>
        <div class="imp-result"></div>
      </div>`)
    .join("");
  let ok = 0;
  for (const s of picks) {
    const row = $(`ip-${s.id}`);
    row.querySelector(".stage").textContent = "Starting…";
    try {
      const res = await call(
        "run_import",
        {
          sourceId: s.id,
          options: { ...flags, name: s.name, mc_version: versions[s.id], renderer: "auto", ram_mb: s.ram_mb || state.settings.default_ram_mb },
        },
        { quiet: true },
      );
      ok++;
      upsertProfile(res.profile);
      const r = res.report;
      const parts = [
        `${r.copied_files} files copied`,
        r.mods_matched.length && `${r.mods_matched.length} mods matched`,
        r.local_files.length && `${r.local_files.length} kept as files`,
        r.boosts.installed.length && `${r.boosts.installed.length} boosts`,
        r.skipped.length && `skipped: ${r.skipped.map((k) => k.name).join(", ")}`,
      ].filter(Boolean);
      row.classList.add("done");
      row.querySelector(".stage").textContent = "✓ Done";
      row.querySelector(".bar > div").style.width = "100%";
      row.querySelector(".imp-result").textContent = parts.join(" · ");
      FX.burstAt(row, 40);
    } catch (e) {
      row.classList.add("fail");
      row.querySelector(".stage").textContent = "Failed";
      row.querySelector(".imp-result").textContent = String(e);
    }
  }
  $("imp-done").disabled = false;
  renderSidebar();
  if (ok) toast(`Imported ${ok} profile${ok === 1 ? "" : "s"}`, "They're in your profile list now.");
}

// ---------- events ----------
function wire() {
  // replays
  $("replays-btn").onclick = openReplays;
  $("rp-refresh").onclick = loadReplays;
  $("rp-external").onchange = loadReplays;
  $("rp-source").onchange = (e) => { state.rp.source = e.target.value; renderReplays(); };
  $("rp-q").addEventListener("input", (e) => { state.rp.q = e.target.value; renderReplays(); });
  $("rp-kind").addEventListener("click", (e) => {
    const b = e.target.closest("[data-kind]");
    if (!b) return;
    state.rp.kind = b.dataset.kind;
    $("rp-addfolder").classList.toggle("hidden", b.dataset.kind !== "videos");
    $("rp-q").placeholder = b.dataset.kind === "videos" ? "Search videos…" : "Search replays…";
    document.querySelectorAll("#rp-kind button").forEach((x) => x.classList.toggle("active", x === b));
    FX.moveGlow($("rp-glow"), b);
    renderReplays();
  });
  // Videos: play inside Mikraze.
  $("rp-grid").addEventListener("click", async (e) => {
    const vc = e.target.closest(".vcard[data-video]");
    if (!vc) return;
    const v = (state.videos || []).find((x) => x.path === vc.dataset.video);
    if (!v) return;
    if (e.target.closest("[data-vreveal]")) return call("reveal_video", { path: v.path }).catch(() => {});
    if (e.target.closest("[data-vdelete]")) {
      if (!(await ask(`Delete "${v.name}"?`, "The video file is deleted. This can't be undone.", "Delete"))) return;
      await call("delete_video", { path: v.path });
      state.videos = state.videos.filter((x) => x.path !== v.path);
      renderReplays();
      toast("Video deleted");
      return;
    }
    openVideo(v);
  });
  $("rp-addfolder").onclick = async () => {
    const d = await call("add_video_folder", {}).catch(() => null);
    if (d) { toast("Folder added", d); await loadVideos(); renderReplays(); }
  };
  $("vp-close").onclick = closeVideo;
  $("dlg-video").addEventListener("close", closeVideo);
  $("vp-reveal").onclick = () => vpVideo && call("reveal_video", { path: vpVideo.path }).catch(() => {});
  const ext = () => vpVideo && (closeVideo(), call("open_video_external", { path: vpVideo.path }).catch(() => {}));
  $("vp-ext").onclick = ext;
  $("vp-err-ext").onclick = ext;
  $("vp-speed").onclick = () => {
    const el = $("vp-video"), speeds = [1, 1.5, 2, 0.5, 0.25];
    el.playbackRate = speeds[(speeds.indexOf(el.playbackRate) + 1) % speeds.length];
    $("vp-speed").textContent = el.playbackRate + "×";
  };
  $("vp-video").addEventListener("error", () => { if ($("vp-video").getAttribute("src")) { $("vp-video").classList.add("hidden"); $("vp-err").classList.remove("hidden"); } });
  $("dlg-video").addEventListener("keydown", (e) => {
    const el = $("vp-video");
    if (e.target.tagName === "BUTTON" && (e.key === " " || e.key === "Enter")) return;
    const k = e.key.toLowerCase();
    if (k === " " || k === "k") { e.preventDefault(); el.paused ? el.play() : el.pause(); }
    else if (k === "arrowright") { e.preventDefault(); el.currentTime += 5; }
    else if (k === "arrowleft") { e.preventDefault(); el.currentTime -= 5; }
    else if (k === "f") { e.preventDefault(); document.fullscreenElement ? document.exitFullscreen() : el.requestFullscreen?.(); }
    else if (k === "." && el.paused) el.currentTime += 1 / 30;
    else if (k === "," && el.paused) el.currentTime -= 1 / 30;
  });

  $("rp-grid").addEventListener("click", async (e) => {
    const card = e.target.closest(".rcard[data-path]");
    if (!card) return;
    const path = card.dataset.path;
    if (e.target.closest("[data-reveal]")) return call("reveal_replay", { path }).catch(() => {});
    if (e.target.closest("[data-delete]")) {
      const r = state.replays.find((x) => x.path === path);
      if (!confirm(`Delete the replay "${r?.name}"? This can't be undone.`)) return;
      await call("delete_replay", { path });
      state.replays = state.replays.filter((x) => x.path !== path);
      renderReplays();
      toast("Replay deleted");
      return;
    }
    const r = state.replays.find((x) => x.path === path);
    if (r) openReplayDialog(r, card.querySelector(".thumb img.ready")?.src);
  });

  // replay viewer
  $("rv-close").onclick = () => $("dlg-replay").close();
  $("rv-folder").onclick = () => viewing && call("reveal_replay", { path: viewing.path }).catch(() => {});
  $("rv-delete").onclick = async () => {
    if (!viewing || !confirm(`Delete the replay "${viewing.name}"? This can't be undone.`)) return;
    await call("delete_replay", { path: viewing.path });
    state.replays = state.replays.filter((x) => x.path !== viewing.path);
    $("dlg-replay").close();
    renderReplays();
    toast("Replay deleted");
  };
  $("rv-open").onclick = () => openInEditor().catch(() => {});

  // activation
  $("lock-go").onclick = tryActivate;
  $("lock-code").addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); tryActivate(); } });
  $("lock-code").addEventListener("input", () => $("lock-error").classList.add("hidden"));
  $("st-codes").onclick = openCodes;
  $("cd-close").onclick = () => $("dlg-codes").close();
  $("cd-create").onclick = createCode;
  $("cd-name").addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); createCode(); } });
  $("cd-fresh-copy").onclick = () => copyText($("cd-fresh-code").textContent, $("cd-fresh-copy"));
  $("cd-list").addEventListener("click", (e) => {
    const row = e.target.closest(".cd-row");
    if (!row) return;
    const btn = e.target.closest("button[data-act]");
    if (btn) return codeAction(row.dataset.code, btn.dataset.act);
    if (e.target.classList.contains("code")) {
      navigator.clipboard.writeText(row.dataset.code).then(() => toast("Code copied", row.dataset.code)).catch(() => {});
    }
  });

  // updates
  $("ub-btn").onclick = installUpdate;
  $("st-news").onclick = () => { $("dlg-settings").close(); showWhatsNew(null, $("st-version").textContent.replace(/^v/, "") || (window.MIKRAZE_CHANGELOG?.[0]?.version ?? "")); };
  closeDialogsOnOutsideClick();
  listen("game-crashed", (e) => showCrash(e.payload.profile_id, e.payload.diagnosis));
  $("cr-actions").addEventListener("click", (e) => { const b = e.target.closest("[data-cri]"); if (b) crashAction(+b.dataset.cri, b); });
  $("cr-play").onclick = () => { $("dlg-crash").close(); state.current = crashFor; renderProfile(); $("play-btn")?.click(); };
  window.addEventListener("focus", checkNewCrashes);
  $("p-meta").addEventListener("click", (e) => {
    if (e.target.closest(".chip-crash")) { const p = profile(); if (p && state.crashes[p.id]) showCrash(p.id, state.crashes[p.id]); }
  });
  $("health").addEventListener("click", (e) => {
    const p = profile();
    if (!p) return;
    const f = e.target.closest("[data-hfix]"), u = e.target.closest("[data-hupd]"), rc = e.target.closest("[data-hrecheck]");
    if (f) runFix(p, f.dataset.hfix === "all" ? { all: true } : { issues: [f.dataset.hfix] }, f.dataset.hfix);
    else if (u) {
      const r = state.health[p.id]?.report;
      runFix(p, { updates: u.dataset.hupd === "all" ? r.updates.map((x) => x.file) : [u.dataset.hupd] }, u.dataset.hupd === "all" ? "upd" : u.dataset.hupd);
    } else if (rc) renderHealth(p, true);
  });
  $("st-tune").onclick = async () => {
    if (!(await ask("Tune all profiles for this PC?", `Every profile gets memory for its mod count on this PC and the recommended video settings (render distance ${state.pc?.recommend.video.render_distance}). Keybinds, FOV and other settings stay.`, "Tune them"))) return;
    try {
      const list = await call("tune_profiles", { ids: [] });
      list.forEach(upsertProfile);
      renderProfile();
      toast(`Tuned ${list.length} profile${list.length === 1 ? "" : "s"} for this PC 🔥`, list.map((x) => `${x.name}: ${gbText(x.ram_mb)}`).join(" · "));
    } catch {}
  };
  $("share-btn").onclick = openExport;
  $("ex-go").onclick = doExport;
  $("imp-mkz").onclick = () => openMkz(null);
  $("mkz-go").onclick = doImportMkz;
  listen("open-mkz", (e) => openMkz(e.payload));
  // The HUD mod was updated in the background after a Mikraze update: show the new mod list.
  listen("profiles-changed", async () => {
    try { state.profiles = (await call("bootstrap")).profiles; renderProfile(); } catch {}
  });
  // Drag a .mkz onto the window.
  listen("mikraze://note", async (e) => {
    shaderNotes({ notes: [e.payload] });
    try { state.profiles = (await call("bootstrap")).profiles; renderProfile(); } catch {}
  });
  // Or skin PNGs onto the Skins window.
  const skinsOpen = () => $("dlg-skins").open;
  listen("tauri://drag-enter", (e) => {
    const paths = e.payload.paths || [];
    if (skinsOpen()) { if (paths.some((x) => x.toLowerCase().endsWith(".png"))) $("dlg-skins").classList.add("dragging"); return; }
    if (paths.some((x) => x.toLowerCase().endsWith(".mkz"))) $("drop-overlay").classList.remove("hidden");
  });
  listen("tauri://drag-leave", () => { $("drop-overlay").classList.add("hidden"); $("dlg-skins").classList.remove("dragging"); });
  listen("tauri://drag-drop", (e) => {
    $("drop-overlay").classList.add("hidden");
    if (skinsOpen()) {
      $("dlg-skins").classList.remove("dragging");
      return skAddPaths((e.payload.paths || []).filter((x) => x.toLowerCase().endsWith(".png")));
    }
    const f = (e.payload.paths || []).find((x) => x.toLowerCase().endsWith(".mkz"));
    if (f) openMkz(f);
  });
  $("upd-check").onclick = () => (updateReady ? installUpdate() : checkForUpdate(true));
  setInterval(() => checkForUpdate(false), 10 * 60 * 1000);
  window.addEventListener("focus", () => { if (Date.now() - lastUpdateCheck > 5 * 60 * 1000) checkForUpdate(false); });
  $("st-check-update").onclick = () => { $("st-update-status").textContent = "· checking…"; checkForUpdate(true); };
  listen("update-progress", (e) => {
    const { downloaded, total, done } = e.payload;
    if (done) { $("ub-btn").textContent = "Restarting…"; $("ub-fill").style.width = "100%"; return; }
    if (total) $("ub-fill").style.width = `${Math.round((downloaded / total) * 100)}%`;
    $("ub-btn").textContent = total ? `${Math.round((downloaded / total) * 100)}%` : `${(downloaded / 1048576).toFixed(1)} MB`;
  });

  // prism
  $("st-prism-browse").onclick = async () => {
    const path = await call("pick_prism_exe", {}).catch(() => null);
    if (!path) return;
    $("st-prism").value = path;
    state.prism = await call("prism_status", { exe: path }, { quiet: true }).catch(() => null);
    renderPrismStatus();
  };

  // import
  $("import-btn").onclick = () => openImport().catch(() => {});
  $("imp-cancel").onclick = () => $("dlg-import").close();
  $("imp-done").onclick = () => $("dlg-import").close();
  $("imp-list").addEventListener("change", updateImportButton);
  $("imp-go").onclick = () => runImports().catch(() => {});
  $("imp-browse").onclick = async () => {
    try {
      const found = await call("scan_import_folder", {});
      for (const s of found) if (!importSources.some((x) => x.id === s.id)) importSources.unshift(s);
      renderImportList();
      found.forEach((s) => { const c = document.querySelector(`[data-pick="${s.id}"]`); if (c) c.checked = true; });
      updateImportButton();
    } catch {}
  };

  $("win-min").onclick = () => appWindow.minimize();
  $("win-max").onclick = () => appWindow.toggleMaximize();
  $("win-close").onclick = () => appWindow.close();
  window.addEventListener("resize", () => {
    FX.moveGlow($("tab-glow"), document.querySelector("#tabs button.active"));
    FX.moveGlow($("seg-glow"), document.querySelector("#browse-kind button.active"));
  });
  $("profile-list").addEventListener("click", (e) => {
    const b = e.target.closest("[data-id]");
    if (b) selectProfile(b.dataset.id);
  });
  $("new-profile-btn").onclick = openNewProfile;
  document.querySelector('[data-action="new-profile"]').onclick = openNewProfile;
  $("np-snapshots").onchange = loadVersions;
  $("np-ram").oninput = (e) => ($("np-ram-val").textContent = mb(+e.target.value));
  $("np-create").onclick = (e) => {
    e.preventDefault();
    $("dlg-new").close();
    createProfile().catch(() => {});
  };

  $("settings-btn").onclick = openSettings;
  $("st-ram").oninput = (e) => ($("st-ram-val").textContent = mb(+e.target.value));
  $("st-save").onclick = (e) => {
    e.preventDefault();
    $("dlg-settings").close();
    saveSettings().catch(() => {});
  };

  $("account-btn").onclick = (e) => {
    e.stopPropagation();
    $("account-menu").classList.toggle("hidden");
  };
  document.addEventListener("click", () => $("account-menu").classList.add("hidden"));
  $("account-menu").addEventListener("click", async (e) => {
    e.stopPropagation();
    const sk = e.target.closest("[data-skin-acc]");
    if (sk || e.target.closest('[data-acc-action="skins"]')) {
      $("account-menu").classList.add("hidden");
      return openSkins(sk ? sk.dataset.skinAcc : currentAccount()?.key);
    }
    const rm = e.target.closest("[data-remove-acc]");
    const pick = e.target.closest("[data-pick]");
    const act = e.target.closest("[data-acc-action]");
    if (rm) {
      const acc = state.accounts.find((a) => a.uuid === rm.dataset.removeAcc);
      if (!acc || !(await ask(`Remove ${acc.name}?`, "You can add it again any time.", "Remove"))) return;
      state.accounts = await call("remove_account", { uuid: acc.uuid });
      renderAccount();
    } else if (pick) {
      await switchAccount(pick.dataset.pick, pick);
    } else if (act?.dataset.accAction === "offline") {
      $("account-menu").classList.add("hidden");
      $("off-name").value = "";
      $("dlg-offline").showModal();
    } else if (act?.dataset.accAction === "online") {
      $("account-menu").classList.add("hidden");
      addOnlineAccount();
    } else if (act?.dataset.accAction === "refresh") {
      state.prism = await call("prism_status", {});
      renderAccount();
      loadSkins();
    }
  });
  $("account-menu").addEventListener("keydown", (e) => {
    const pick = e.target.closest?.("[data-pick]");
    if (pick && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); switchAccount(pick.dataset.pick, pick); }
  });
  $("on-reopen").onclick = () => call("open_prism_accounts", {}).catch(() => {});
  $("dlg-online").addEventListener("close", () => clearInterval(onlineWatch));
  $("off-add").onclick = async (e) => {
    e.preventDefault();
    try {
      state.accounts = await call("add_offline", { name: $("off-name").value });
      // A newly added offline account becomes the one you play with.
      const added = state.accounts.find((a) => a.active);
      if (added) {
        const r = await call("select_account", { source: "local", id: added.uuid });
        state.accounts = r.accounts; state.settings = r.settings; state.prism = r.prism;
      }
      renderAccount();
      renderProfile();
      loadSkins();
      $("dlg-offline").close();
    } catch {}
  };

  $("tabs").addEventListener("click", (e) => {
    const b = e.target.closest("[data-tab]");
    if (b) showTab(b.dataset.tab);
  });
  $("play-btn").onclick = () => launch().catch(() => {});

  const contentClick = async (e) => {
    const p = profile();
    const rm = e.target.closest("[data-remove]");
    if (rm) {
      const c = p.content.find((x) => x.project_id === rm.dataset.remove);
      if (!confirm(`Remove ${c?.title}?`)) return;
      const res = await call("remove_content", { profileId: p.id, projectId: rm.dataset.remove });
      upsertProfile(res.profile);
      shaderNotes(res.report);
      renderProfile();
    }
  };
  const contentChange = async (e) => {
    const t = e.target.closest("[data-toggle]");
    if (!t) return;
    const p = profile();
    const res = await call("set_enabled", { profileId: p.id, projectId: t.dataset.toggle, enabled: t.checked });
    upsertProfile(res.profile);
    shaderNotes(res.report);
    renderProfile();
  };
  for (const id of ["mods-list", "packs-list"]) {
    $(id).addEventListener("click", contentClick);
    $(id).addEventListener("change", contentChange);
  }
  $("recheck-btn").onclick = addBoosts;
  $("bb-btn").onclick = addBoosts;
  $("p-meta").addEventListener("click", (e) => {
    if (e.target.closest('[data-action="boost"]')) { showTab("mods"); addBoosts(); }
  });

  $("browse-kind").addEventListener("click", (e) => {
    const b = e.target.closest("[data-kind]");
    if (!b) return;
    state.browse.kind = b.dataset.kind;
    document.querySelectorAll("#browse-kind button").forEach((x) => x.classList.toggle("active", x === b));
    FX.moveGlow($("seg-glow"), b);
    runSearch();
  });
  $("browse-q").addEventListener("input", (e) => {
    state.browse.q = e.target.value;
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => runSearch(), 300);
  });
  $("browse-more").onclick = () => runSearch(true);
  $("browse-results").addEventListener("click", async (e) => {
    const b = e.target.closest("[data-install]");
    if (!b) return;
    const p = profile();
    b.disabled = true;
    b.textContent = "Installing…";
    try {
      const kind = state.browse.kind === "performance" ? "mod" : state.browse.kind;
      const res = await call("install", { profileId: p.id, projectId: b.dataset.install, kind });
      upsertProfile(res.profile);
      shaderNotes(res.report);
      b.textContent = "✓ Installed";
      b.classList.remove("hot");
      b.classList.add("done");
      FX.burstAt(b, 40);
      renderProfile();
      reportToast(res.report, "Installed");
      if (kind === "shader") offerOpenGl(res.profile);
    } catch {
      b.disabled = false;
      b.textContent = "Install";
    }
  });

  // Memory: slider, exact number or a preset. Saved on its own as soon as you let go.
  $("ps-ram").oninput = (e) => { psDirty.add("ram"); showRam(+e.target.value, "slider"); };
  $("ps-ram").onchange = (e) => saveRam(+e.target.value);
  $("ps-ram-gb").oninput = (e) => { psDirty.add("ram"); const v = gbToMb(e.target.value); if (v) showRam(v, "box"); };
  $("ps-ram-gb").onchange = (e) => { const v = gbToMb(e.target.value); if (v) saveRam(v); else showRam(profile().ram_mb); };
  $("ps-ram-gb").onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); e.target.blur(); } };
  $("ps-ram-presets").onclick = (e) => { const b = e.target.closest("[data-gb]"); if (b) saveRam(+b.dataset.gb * 1024); };
  for (const [id, key] of [["ps-name", "name"], ["ps-server", "server"], ["ps-renderer", "renderer"]]) {
    $(id).addEventListener("input", () => psDirty.add(key));
  }
  $("ps-save").onclick = () => {
    const p = profile();
    const renderer = $("ps-renderer").value;
    withBusy(p.id, async () => {
      const res = await call("update_profile", {
        id: p.id,
        name: $("ps-name").value,
        ramMb: Number($("ps-ram").value),
        renderer: renderer !== p.renderer ? renderer : null,
        joinServer: $("ps-server").value,
      });
      psDirty.clear();
      upsertProfile(res.profile);
      renderProfile();
      toast("Profile saved");
      reportToast(res.report, "Renderer updated");
    }).catch(() => {});
  };
  $("ps-folder").onclick = () => call("open_folder", { profileId: state.current, sub: null }).catch(() => {});
  $("folder-btn").onclick = (e) => {
    e.stopPropagation();
    $("folder-menu").classList.toggle("hidden");
  };
  document.addEventListener("click", () => $("folder-menu").classList.add("hidden"));
  $("folder-menu").addEventListener("click", (e) => {
    e.stopPropagation();
    const b = e.target.closest("[data-sub]");
    if (!b) return;
    $("folder-menu").classList.add("hidden");
    call("open_folder", { profileId: state.current, sub: b.dataset.sub || null }).catch(() => {});
  });
  $("ps-delete").onclick = async () => {
    const p = profile();
    if (!confirm(`Delete "${p.name}"? Its mods, settings and worlds will be deleted too.`)) return;
    await call("delete_profile", { id: p.id });
    state.profiles = state.profiles.filter((x) => x.id !== p.id);
    state.current = state.profiles[0]?.id || null;
    renderProfile();
    renderSidebar();
  };

  listen("progress", (e) => {
    const pid = e.payload.profile_id;
    if (pid === "import-mkz" || pid.startsWith("export:")) {
      const p = e.payload.progress;
      const el = pid === "import-mkz" ? $("mkz-status-text") : $("ex-status-text");
      el.textContent = p.total > 1 ? `${p.stage} · ${p.done}/${p.total}` : p.stage;
      return;
    }
    if (pid.startsWith("import:")) {
      const row = $(`ip-${pid.slice(7)}`);
      const p = e.payload.progress;
      if (row) {
        row.querySelector(".stage").textContent = p.total > 1 ? `${p.stage} · ${p.done}/${p.total}` : p.stage;
        row.querySelector(".bar > div").style.width = p.total ? `${Math.round((p.done / p.total) * 100)}%` : "8%";
      }
      return;
    }
    if (viewing && $("dlg-replay").open && !$("rv-status").classList.contains("hidden")) {
      const p = e.payload.progress;
      $("rv-status-text").textContent = p.total > 1 ? `${p.stage} · ${Math.round((p.done / p.total) * 100)}%` : p.stage;
    }
    if (e.payload.profile_id === state.current || state.busy.has("creating")) setProgress(e.payload.progress);
  });
  listen("game-log", (e) => {
    const { profile_id, line } = e.payload;
    const lines = (state.log[profile_id] ||= []);
    lines.push(line);
    if (lines.length > 3000) lines.splice(0, lines.length - 3000);
    if (profile_id === state.current && !$("tab-log").classList.contains("hidden")) {
      const el = $("log");
      const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
      el.textContent += (el.textContent ? "\n" : "") + line;
      if (atBottom) el.scrollTop = el.scrollHeight;
    }
  });
  listen("game-state", (e) => {
    const { profile_id, running, exit_code, starting } = e.payload;
    if (!starting && window.Friends) Friends.gameState(profile_id, running);
    if (starting) state.starting.add(profile_id); else state.starting.delete(profile_id);
    if (starting) { renderProfile(); return; }
    if (running) { state.running.add(profile_id); state.runStart[profile_id] = Date.now(); delete state.crashes[profile_id]; }
    else {
      state.running.delete(profile_id);
      // Fold the live session into the saved number right away; the backend saved it too.
      if (state.runStart[profile_id]) state.playtime[profile_id] = playSecs(profile_id);
      delete state.runStart[profile_id];
      setTimeout(refreshPlaytime, 1500);
      // The crash helper opens on its own ("game-crashed"); this is only the fallback.
      if (exit_code && exit_code !== 0) setTimeout(() => { if (!$("dlg-crash").open) toast("The game closed with an error", `Exit code ${exit_code}. Check the Game log tab.`, true); }, 2500);
    }
    setProgress(null);
    renderProfile();
  });
}

// ---------- share profiles (.mkz) ----------
function openExport() {
  const p = profile();
  if (!p) return;
  $("ex-name").textContent = p.name;
  $("ex-status").classList.add("hidden");
  $("ex-status").classList.remove("done");
  $("ex-go").disabled = false;
  $("ex-go").textContent = "Save .mkz…";
  $("ex-worlds-n").textContent = "can make the file big";
  $("dlg-export").showModal();
}
async function doExport() {
  const p = profile();
  const options = {
    settings: $("ex-settings").checked, servers: $("ex-servers").checked, configs: $("ex-configs").checked,
    packs: $("ex-packs").checked, worlds: $("ex-worlds").checked, bundle_downloads: $("ex-bundle").checked,
  };
  const st = $("ex-status");
  $("ex-go").disabled = true;
  st.classList.remove("hidden", "done");
  $("ex-status-text").textContent = "Choose where to save it…";
  try {
    const sum = await call("export_profile", { id: p.id, options }, { quiet: true });
    if (!sum) { st.classList.add("hidden"); $("ex-go").disabled = false; return; }
    st.classList.add("done");
    $("ex-status-text").textContent = `Saved ${fmtSize(sum.bytes)} · ${sum.path}`;
    $("ex-go").textContent = "Done";
    $("ex-go").disabled = false;
    $("ex-go").onclick = () => $("dlg-export").close();
    toast("Profile ready to share 🔥", `${sum.path.split(/[\\/]/).pop()} · ${fmtSize(sum.bytes)}. Send it to your friend.`);
  } catch (e) {
    st.classList.add("hidden");
    $("ex-go").disabled = false;
    toast("Couldn't save the profile", String(e), true);
  }
}

let mkzPath = null;
async function openMkz(path) {
  if (!path) path = await call("pick_mkz", {}).catch(() => null);
  if (!path) return;
  let pv;
  try { pv = await call("preview_mkz", { path }, { quiet: true }); }
  catch (e) { toast("Can't open that file", String(e), true); return; }
  mkzPath = path;
  const m = pv.manifest;
  if ($("dlg-import").open) $("dlg-import").close();
  $("mkz-from").textContent = `${path.split(/[\\/]/).pop()} · ${fmtSize(pv.bytes)} · made with ${m.made_with}`;
  $("mkz-ver").textContent = m.mc_version;
  const taken = new Set(state.profiles.map((x) => x.name.toLowerCase()));
  $("mkz-name").value = taken.has(m.name.toLowerCase()) ? `${m.name} (shared)` : m.name;
  const chips = [
    `<b>${pv.mods}</b> mods`,
    pv.resourcepacks && `<b>${pv.resourcepacks}</b> resource packs`,
    pv.shaders && `<b>${pv.shaders}</b> shaders`,
    m.includes.settings && "settings &amp; keybinds",
    m.includes.servers && "server list",
    m.includes.configs && "mod configs",
    m.includes.worlds.length && `<b>${m.includes.worlds.length}</b> world${m.includes.worlds.length > 1 ? "s" : ""}`,
    `<b>${mb(m.ram_mb)}</b> RAM`,
    m.renderer === "auto" ? "Vulkan auto" : m.renderer === "vulkan" ? "Vulkan" : "OpenGL",
  ].filter(Boolean);
  $("mkz-chips").innerHTML = chips.map((c) => `<span>${c}</span>`).join("");
  $("mkz-note").textContent = pv.to_download
    ? `${pv.to_download} mod${pv.to_download > 1 ? "s" : ""}/pack${pv.to_download > 1 ? "s" : ""} will be downloaded from Modrinth (same versions as your friend's). Needs internet.`
    : "Everything is inside the file.";
  $("mkz-status").classList.add("hidden");
  $("mkz-go").disabled = false;
  $("dlg-mkz").showModal();
}
async function doImportMkz() {
  $("mkz-go").disabled = true;
  $("mkz-status").classList.remove("hidden", "done");
  $("mkz-status-text").textContent = "Importing…";
  try {
    const res = await call("import_mkz", { path: mkzPath, name: $("mkz-name").value }, { quiet: true });
    upsertProfile(res.profile);
    state.current = res.profile.id;
    $("dlg-mkz").close();
    state.view = "profile";
    renderProfile();
    refreshPlaytime();
    const sk = res.report.skipped;
    toast(`Imported ${res.profile.name} 🔥`, sk.length ? `Couldn't get: ${sk.map((x) => `${x.name} (${x.reason})`).join(" · ")}` : "Same version, mods and settings. Press Play!", sk.length > 0);
  } catch (e) {
    $("mkz-status").classList.add("hidden");
    $("mkz-go").disabled = false;
    toast("Import failed", String(e), true);
  }
}

// ---------- this PC ----------
const gbText = (m) => { const g = m / 1024; return `${Number.isInteger(g) ? g : g.toFixed(1)} GB`; };
async function loadPc() {
  try { state.pc = await call("pc_info", {}, { quiet: true }); } catch { return; }
  const pc = state.pc, s = pc.specs, gpu = mainGpu(s);
  // Effects suit this PC unless you picked them yourself.
  let userFx = null;
  try { userFx = localStorage.getItem("mikraze-fx-user"); } catch {}
  if (state.settings.adapt_to_pc !== false && !userFx) FX.setLevel(pc.recommend.effects === "low" ? "lite" : "full");
  // Say hello once per PC (and when the hardware changes).
  const fp = `${s.cpu}|${s.ram_mb >> 10}|${gpu?.name || ""}`;
  let seen = null;
  try { seen = localStorage.getItem("mikraze-pc"); localStorage.setItem("mikraze-pc", fp); } catch {}
  if (seen !== fp && state.settings.adapt_to_pc !== false) {
    toast(`Tuned for this PC: ${pc.tier_label} 🔥`, `${gbText(s.ram_mb)} RAM · ${gpu ? gpu.name : s.cpu}. New profiles get ${gbText(pc.recommend.ram_mb)} and video settings that fit. See Settings → This PC.`);
  }
  if (profile()) renderHealth(profile(), true);
}
function mainGpu(s) {
  return [...(s.gpus || [])].sort((a, b) => (b.discrete - a.discrete) || (b.vram_mb - a.vram_mb))[0];
}
function renderPcCard() {
  const pc = state.pc;
  if (!pc) return;
  const s = pc.specs, r = pc.recommend, v = r.video;
  const gpus = s.gpus.length ? s.gpus.map((g) => `${esc(g.name)}${g.vram_mb ? ` · ${gbText(g.vram_mb)}` : g.discrete ? "" : " (built-in)"}`).join("<br>") : "Unknown";
  $("pc-card").innerHTML = `
    <div class="pc-tier"><span class="badge-tier ${s.tier}">${pc.tier_label}</span><small>${esc(s.tier_reason)}</small></div>
    <span class="k">CPU</span><span class="v" title="${esc(s.cpu)}">${esc(s.cpu)} · ${s.cores} cores / ${s.threads} threads</span>
    <span class="k">RAM</span><span class="v">${gbText(s.ram_mb)}</span>
    <span class="k">Graphics</span><span class="v">${gpus}</span>
    <span class="k">Vulkan</span><span class="v">${pc.vulkan ? "Yes (faster rendering on)" : "No (OpenGL)"}</span>
    <span class="k">System</span><span class="v">${esc(s.os)}</span>
    <span class="k">Suits it</span><span class="v wrap">${gbText(r.ram_mb)} per profile (max ${gbText(r.max_ram_mb)}) · render distance ${v.render_distance} · ${v.graphics ? "Fancy" : "Fast"} graphics · ${r.effects === "low" ? "lite" : "full"} effects</span>`;
  $("pc-tune-hint").textContent = `Sets every profile's memory for its mod count and the video settings above. Keybinds and other settings stay.`;
}

// ---------- mod check ----------
function healthKey(p) {
  return p.id + "|" + p.mc_version + "|" + p.loader_version + "|" + p.ram_mb + "|" + p.content.filter((c) => c.kind === "mod").map((c) => c.file_name + (c.enabled ? "" : "-")).sort().join(",");
}
async function renderHealth(p, force = false) {
  const box = $("health");
  const key = healthKey(p);
  const cached = state.health[p.id];
  if (cached?.report && cached.key === key && !force) return drawHealth(p, cached.report);
  if (cached?.loading === key && !force) return;
  state.health[p.id] = { ...cached, loading: key };
  if (!cached?.report) { box.className = "health"; box.innerHTML = `<div class="hc-head"><span class="hc-icon"><span class="on-spinner"></span></span><span class="hc-text"><b>Checking mods…</b><small>Versions, dependencies and mods that crash together</small></span></div>`; }
  try {
    const report = await call("mod_health", { id: p.id }, { quiet: true });
    state.health[p.id] = { key, report };
    if (profile()?.id === p.id) drawHealth(p, report);
  } catch (e) {
    state.health[p.id] = {};
    box.innerHTML = "";
  }
}
function drawHealth(p, r, busy = null) {
  const box = $("health");
  const errors = r.issues.filter((i) => i.severity === "error"), warns = r.issues.filter((i) => i.severity === "warning");
  const fixable = r.issues.filter((i) => i.fix.type !== "manual");
  const running = state.running.has(p.id);
  box.className = "health " + (errors.length ? "bad" : warns.length ? "warn" : "good");
  let title, sub, icon;
  if (errors.length) { title = `${errors.length} problem${errors.length > 1 ? "s" : ""} will stop the game`; icon = "⛔"; }
  else if (warns.length) { title = `${warns.length} thing${warns.length > 1 ? "s" : ""} to look at`; icon = "⚠️"; }
  else { title = "All mods work together"; icon = "✓"; }
  sub = `${r.mods} mods checked` + (r.updates.length ? ` · ${r.updates.length} update${r.updates.length > 1 ? "s" : ""} available` : r.online ? " · all up to date" : "");
  const dis = busy || running ? "disabled" : "";
  const actions = [
    fixable.length ? `<button class="btn hot small" data-hfix="all" ${dis}>${busy === "all" ? "Fixing…" : `⚡ Fix ${fixable.length > 1 ? "all" : "it"}`}</button>` : "",
    r.updates.length ? `<button class="btn small" data-hupd="all" ${dis}>${busy === "upd" ? "Updating…" : `↑ Update all (${r.updates.length})`}</button>` : "",
    `<button class="btn small ghost" data-hrecheck title="Check again" ${busy ? "disabled" : ""}>↻</button>`,
  ].join("");
  const row = (dot, b, small, btn) => `<div class="hc-row"><span class="hc-dot ${dot}"></span><span class="t"><b>${b}</b><small>${small}</small></span>${btn}</div>`;
  const issueRows = r.issues.map((i) => row(i.severity, esc(i.title), esc(i.detail),
    i.fix.type === "manual" ? `<span class="tag">${esc(i.fix_label)}</span>` : `<button class="btn small" data-hfix="${esc(i.id)}" ${dis}>${busy === i.id ? "…" : esc(i.fix_label)}</button>`)).join("");
  const updRows = r.updates.map((u) => row("update", esc(u.name), `${esc(u.from)} → ${esc(u.to)}`, `<button class="btn small ghost" data-hupd="${esc(u.file)}" ${dis}>${busy === u.file ? "…" : "Update"}</button>`)).join("");
  box.innerHTML = `<div class="hc-head"><span class="hc-icon">${icon}</span><span class="hc-text"><b>${title}</b><small>${sub}</small></span><span class="hc-actions">${actions}</span></div>` +
    (issueRows || updRows ? `<div class="hc-list">${issueRows}${updRows ? `<div class="hc-sub">Updates</div>${updRows}` : ""}</div>` : "") +
    (running ? `<div class="hc-note">Close Minecraft to fix or update mods.</div>` : r.online_error ? `<div class="hc-note">${esc(r.online_error)}</div>` : "");
}
async function runFix(p, opts, busy) {
  const cached = state.health[p.id]?.report;
  if (cached) drawHealth(p, cached, busy);
  try {
    const res = await call("fix_mods", { id: p.id, all: !!opts.all, issues: opts.issues || [], updates: opts.updates || [] }, { quiet: true });
    upsertProfile(res.profile);
    state.health[p.id] = { key: healthKey(res.profile), report: res.health };
    renderProfile();
    const f = res.fix;
    const left = res.health.issues.filter((i) => i.severity === "error").length;
    toast(f.done.length ? `Fixed ${f.done.length} thing${f.done.length > 1 ? "s" : ""} 🔥` : "Nothing changed",
      [f.done.join(" · "), f.failed.length ? `Couldn't: ${f.failed.map((x) => `${x.name} (${x.reason})`).join(" · ")}` : "", left ? `${left} problem${left > 1 ? "s" : ""} left` : ""].filter(Boolean).join("  —  "),
      f.failed.length > 0 || left > 0);
  } catch (e) {
    if (cached) drawHealth(p, cached);
    toast("Couldn't fix that", String(e), true);
  }
}

// ---------- click outside a window to close it ----------
// Works like Esc. Not for the Microsoft sign-in (you'd lose the code), not while a window is busy,
// and not when a click started inside (e.g. selecting text and letting go outside).
function closeDialogsOnOutsideClick() {
  const outside = (d, e) => {
    const r = d.getBoundingClientRect();
    return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
  };
  const busy = (d) => !!d.querySelector(".ex-status:not(.hidden):not(.done)") || d.dataset.busy === "1";
  document.querySelectorAll("dialog").forEach((d) => {
    if (d.id === "dlg-login") return;
    let downOutside = false;
    d.addEventListener("mousedown", (e) => { downOutside = e.target === d && outside(d, e); });
    d.addEventListener("click", (e) => {
      const close = downOutside && e.target === d && outside(d, e) && !busy(d);
      downOutside = false;
      if (!close) return;
      const ev = new Event("cancel", { cancelable: true });
      d.dispatchEvent(ev);
      if (!ev.defaultPrevented) d.close();
    });
  });
}

// ---------- what's new ----------
function cmpVer(a, b) {
  const pa = String(a).split(/[.+-]/).map((x) => parseInt(x, 10) || 0), pb = String(b).split(/[.+-]/).map((x) => parseInt(x, 10) || 0);
  for (let i = 0; i < 3; i++) if ((pa[i] || 0) !== (pb[i] || 0)) return (pa[i] || 0) - (pb[i] || 0);
  return 0;
}
// Shows what changed after `from` up to `to` (both included in the range from < v <= to).
// With no `from` it shows the last few versions (opened from Settings).
function showWhatsNew(from, to) {
  const all = window.MIKRAZE_CHANGELOG || [];
  const list = from ? all.filter((e) => cmpVer(e.version, from) > 0 && cmpVer(e.version, to) <= 0) : all.filter((e) => cmpVer(e.version, to) <= 0).slice(0, 6);
  if (!list.length) return false;
  const count = list.reduce((n, e) => n + e.items.length, 0);
  $("news-eyebrow").textContent = from ? `Updated from ${from} to ${to} · ${count} new thing${count > 1 ? "s" : ""}` : `Mikraze ${to}`;
  $("news-title").textContent = from && list.length > 1 ? `${list.length} updates since v${from}` : "What's new";
  $("news-list").innerHTML = list.map((e, i) => `
    <div class="news-ver" style="animation-delay:${Math.min(i, 8) * 0.05}s">
      <div class="news-ver-h"><span class="v ${i ? "old" : ""}">v${esc(e.version)}</span><b>${esc(e.title)}</b></div>
      ${e.items.map(([ic, t, d]) => `<div class="news-item"><span class="ic">${ic}</span><span><b>${esc(t)}</b><small>${esc(d)}</small></span></div>`).join("")}
    </div>`).join("");
  $("dlg-news").showModal();
  $("news-list").scrollTop = 0;
  FX.burst?.(window.innerWidth / 2, window.innerHeight / 3, 60);
  return true;
}
async function checkWhatsNew() {
  let w;
  try { w = await call("whats_new", {}, { quiet: true }); } catch { return; }
  // Fresh install, same version, or a downgrade: just remember this version.
  if (w.previous && cmpVer(w.previous, w.current) < 0) {
    // Wait for the splash and any crash screen to be out of the way.
    const go = () => ($("dlg-crash").open || document.getElementById("splash") ? setTimeout(go, 700) : showWhatsNew(w.previous, w.current));
    setTimeout(go, 900);
  }
  call("whats_new_seen", {}, { quiet: true }).catch(() => {});
}

// ---------- crash helper ----------
let crashFor = null;
function showCrash(profileId, d) {
  state.crashes[profileId] = d;
  crashFor = profileId;
  const p = state.profiles.find((x) => x.id === profileId);
  const when = d.when ? new Date(d.when * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : "";
  $("cr-eyebrow").textContent = `${p ? p.name : "Minecraft"} crashed${when ? " at " + when : ""}`;
  $("cr-title").textContent = d.title;
  $("cr-expl").textContent = d.explanation;
  $("cr-culprits").innerHTML = d.culprits.map((c) => `<span>${esc(c.name)}${c.file ? `<small>${esc(c.file)}</small>` : ""}</span>`).join("");
  $("cr-actions").innerHTML = d.actions.map((a, i) => `<button type="button" class="btn ${a.primary ? "hot" : "ghost"}" data-cri="${i}">${a.primary ? "⚡ " : ""}${esc(a.label)}</button>`).join("");
  $("cr-lines").textContent = d.key_lines.length ? d.key_lines.join("\n") : d.exception || "No details in the report.";
  $("cr-details").open = false;
  $("cr-status").classList.add("hidden");
  $("cr-play").classList.add("hidden");
  if (!$("dlg-crash").open) $("dlg-crash").showModal();
  if (p && profile()?.id === p.id) renderProfile();
}
async function crashAction(i, btn) {
  const d = state.crashes[crashFor], a = d?.actions[i];
  if (!a) return;
  const id = crashFor;
  if (a.action.type === "mod_check") {
    $("dlg-crash").close();
    state.current = id; state.view = "profile";
    renderProfile();
    document.querySelector('[data-tab="mods"]')?.click();
    const p = profile();
    if (p) { await renderHealth(p, true); $("health").scrollIntoView({ behavior: "smooth", block: "start" }); }
    return;
  }
  const quiet = ["update_drivers", "open_worlds", "open_report"].includes(a.action.type);
  btn.disabled = true;
  if (!quiet) { $("cr-status").classList.remove("hidden", "done"); $("cr-status-text").textContent = "Working on it…"; }
  try {
    const res = await call("crash_fix", { id, action: a.action }, { quiet: true });
    if (quiet) { btn.disabled = false; return; }
    upsertProfile(res.profile);
    btn.classList.add("done");
    btn.textContent = "✓ " + a.label;
    const st = $("cr-status");
    st.classList.add("done");
    $("cr-status-text").textContent = res.report.skipped.length
      ? `Done, but: ${res.report.skipped.map((x) => `${x.name} (${x.reason})`).join(" · ")}`
      : `${res.report.installed.join(" · ") || "Done"}. Try playing again.`;
    $("cr-play").classList.remove("hidden");
    delete state.health[id];
    renderProfile();
  } catch (e) {
    btn.disabled = false;
    $("cr-status").classList.add("hidden");
    toast("Couldn't do that", String(e), true);
  }
}
let lastCrashCheck = 0;
async function checkNewCrashes() {
  if (Date.now() - lastCrashCheck < 8000) return;
  lastCrashCheck = Date.now();
  try {
    const list = await call("new_crashes", {}, { quiet: true });
    for (const c of list) state.crashes[c.profile_id] = c.diagnosis;
    if (list.length && !$("dlg-crash").open) showCrash(list[0].profile_id, list[0].diagnosis);
  } catch {}
}

// ---------- memory (RAM) ----------
function gbToMb(v) {
  const n = parseFloat(String(v).replace(",", "."));
  if (!isFinite(n) || n <= 0) return 0;
  return Math.min(32768, Math.max(1024, Math.round((n * 1024) / 512) * 512));
}
function showRam(v, from) {
  if (from !== "slider") $("ps-ram").value = v;
  FX.paintRange($("ps-ram"));
  if (from !== "box") $("ps-ram-gb").value = +(v / 1024).toFixed(1);
  $("ps-ram-val").textContent = mb(v);
  document.querySelectorAll("#ps-ram-presets [data-gb]").forEach((b) => b.classList.toggle("on", +b.dataset.gb * 1024 === v));
}
let ramSaving = 0;
async function saveRam(v) {
  const p = profile();
  if (!p) return;
  showRam(v);
  const mine = ++ramSaving;
  try {
    const res = await call("update_profile", { id: p.id, name: null, ramMb: v, renderer: null, joinServer: null });
    if (mine !== ramSaving) return; // a newer change is on its way
    psDirty.delete("ram");
    upsertProfile(res.profile);
    renderProfile();
    const hint = $("ps-ram-hint");
    hint.textContent = `✓ Saved: ${mb(res.profile.ram_mb)}. Takes effect the next time you press Play.`;
    hint.classList.add("saved");
    clearTimeout(saveRam.t);
    saveRam.t = setTimeout(() => { hint.textContent = "Saves right away. Takes effect the next time you press Play."; hint.classList.remove("saved"); }, 3500);
  } catch {}
}

// ---------- start ----------
(async function init() {
  wire();
  const b = await call("bootstrap");
  state.profiles = b.profiles;
  state.accounts = b.accounts;
  state.settings = b.settings;
  state.vulkan = b.vulkan;
  state.perfMods = b.perf_mods;
  state.prism = b.prism;
  state.playtime = b.playtime || {};
  setTimeout(loadPc, 300);
  checkWhatsNew();
  setTimeout(checkNewCrashes, 1500);
  if (b.open_file) setTimeout(() => openMkz(b.open_file), 600);
  setInterval(() => { if (state.running.size) updatePlayChips(); }, 15000);
  window.addEventListener("focus", refreshPlaytime);
  loadSkins();
  renderActivation(b.activation);
  $("st-dir").textContent = b.data_dir;
  $("st-version").textContent = "v" + b.version;
  state.current = state.profiles[0]?.id || null;
  renderAccount();
  renderProfile();
  renderSidebar();
  FX.hideSplash();
  setTimeout(() => checkForUpdate(false), 2500);
  recheckActivation();
  // The launcher itself checks every minute and sends the result here.
  window.__TAURI__.event.listen("activation", (e) => applyActivation(e.payload));
  window.addEventListener("focus", recheckActivation);
  document.fonts.ready.then(() => FX.moveGlow($("tab-glow"), document.querySelector("#tabs button.active")));
})();

// Shaders moved a profile to OpenGL (or back to Vulkan): say so.
function shaderNotes(report) {
  for (const n of report?.notes || []) toast(n.includes("OpenGL") ? "Shaders need OpenGL" : "Back on Vulkan", n);
}
