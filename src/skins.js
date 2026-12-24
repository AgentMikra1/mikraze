// Skins: a library of skins, a 3D preview, and wearing them.
// Microsoft accounts change their real skin and cape (everyone sees them); offline accounts get a
// Mikraze skin that Mikraze players see in game. Uses globals from app.js ($, esc, state, call, toast...).

const sk = {
  key: null,        // account being dressed
  acc: null,        // what it wears now (from skin_account)
  lib: [],          // library
  sel: null,        // selected library skin id
  arms: "classic",
  viewer: null,
  shown: "",        // data url in the viewer
  busy: false,
};

function skAccounts() {
  return allAccounts();
}

// ---------- drawing ----------

const skImgs = {};
function skImage(url) {
  if (!skImgs[url]) {
    const img = new Image();
    img.src = url;
    skImgs[url] = img.decode().then(() => img).catch(() => null);
  }
  return skImgs[url];
}

// The front of a skin (head, body, arms, legs with their outer layers) on a 16x32 canvas.
async function skDrawFront(canvas, url, slim) {
  const img = await skImage(url);
  if (!img) return;
  const c = canvas.getContext("2d");
  c.imageSmoothingEnabled = false;
  c.clearRect(0, 0, 16, 32);
  const a = slim ? 3 : 4;
  const part = (sx, sy, w, h, dx, dy) => c.drawImage(img, sx, sy, w, h, dx, dy, w, h);
  // base layer, then the outer layer on top
  for (const o of [0, 1]) {
    part(8 + (o ? 32 : 0), 8, 8, 8, 4, 0);                       // head
    part(20, 20 + (o ? 16 : 0), 8, 12, 4, 8);                    // body
    part(44, 20 + (o ? 16 : 0), a, 12, 4 - a, 8);                // right arm (left of picture)
    part(36 + (o ? 16 : 0), 52, a, 12, 12, 8);                   // left arm
    part(4, 20 + (o ? 16 : 0), 4, 12, 4, 20);                    // right leg
    part(20 + (o ? -16 : 0), 52, 4, 12, 8, 20);                  // left leg
  }
}

// The back of a cape (what others see) on a 10x16 canvas.
async function skDrawCape(canvas, url) {
  const img = await skImage(url);
  if (!img) return;
  const c = canvas.getContext("2d");
  c.imageSmoothingEnabled = false;
  const k = img.width / 64; // HD capes are bigger
  c.clearRect(0, 0, 10, 16);
  c.drawImage(img, 1 * k, 1 * k, 10 * k, 16 * k, 0, 0, 10, 16);
}

// Old 64x32 skins → 64x64, the way Minecraft does it (left arm and leg mirrored from the right).
function skUpgradeLegacy(img) {
  const cv = document.createElement("canvas");
  cv.width = 64; cv.height = 64;
  const c = cv.getContext("2d");
  c.imageSmoothingEnabled = false;
  c.drawImage(img, 0, 0, 64, 32, 0, 0, 64, 32);
  const limb = (sx, sy, dx, dy) => {
    // faces in a limb strip: [x, y, w, h], and where each goes when mirrored
    const faces = [[4, 0, 4, 4, 4], [8, 0, 4, 4, 8], [0, 4, 4, 12, 8], [4, 4, 4, 12, 4], [8, 4, 4, 12, 0], [12, 4, 4, 12, 12]];
    for (const [fx, fy, w, h, tx] of faces) {
      c.save();
      c.translate(dx + tx + w, dy + fy);
      c.scale(-1, 1);
      c.drawImage(img, sx + fx, sy + fy, w, h, 0, 0, w, h);
      c.restore();
    }
  };
  limb(0, 16, 16, 48); // leg
  limb(40, 16, 32, 48); // arm
  return cv;
}

// A dropped/picked file → base64 64x64 PNG (or throws a friendly message).
async function skReadFile(file) {
  if (!/\.png$/i.test(file.name) && file.type !== "image/png") throw new Error(`${file.name} isn't a PNG skin.`);
  if (file.size > 256 * 1024) throw new Error(`${file.name} is too big to be a skin.`);
  // A data: URL, not a blob: one: the launcher's security policy only lets images load from data:.
  const url = await new Promise((ok, fail) => {
    const r = new FileReader();
    r.onload = () => ok(r.result);
    r.onerror = () => fail(new Error(`Couldn't read ${file.name}.`));
    r.readAsDataURL(file);
  });
  {
    const img = new Image();
    img.src = url;
    try { await img.decode(); } catch { throw new Error(`${file.name} isn't a working PNG image.`); }
    let cv;
    if (img.width === 64 && img.height === 64) {
      cv = document.createElement("canvas");
      cv.width = 64; cv.height = 64;
      cv.getContext("2d").drawImage(img, 0, 0);
      // Keep the original bytes when we can (exactly what the user made).
      if (file.size <= 64 * 1024) {
        const buf = new Uint8Array(await file.arrayBuffer());
        let bin = "";
        for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode(...buf.subarray(i, i + 0x8000));
        return { png: btoa(bin), slim: skLooksSlim(cv) };
      }
    } else if (img.width === 64 && img.height === 32) {
      cv = skUpgradeLegacy(img);
    } else {
      throw new Error(`${file.name} is ${img.width}×${img.height}; skins are 64×64.`);
    }
    return { png: cv.toDataURL("image/png").split(",")[1], slim: skLooksSlim(cv) };
  }
}

// Slim skins leave the 4th column of the arm empty.
function skLooksSlim(cv) {
  try {
    const d = cv.getContext("2d").getImageData(54, 20, 2, 12).data;
    for (let i = 3; i < d.length; i += 4) if (d[i] !== 0) return false;
    return true;
  } catch {
    return false;
  }
}

// ---------- 3D viewer ----------

function skViewer() {
  if (sk.viewer || !window.skinview3d) return sk.viewer;
  const canvas = $("sk-canvas");
  const box = $("sk-view");
  const v = new skinview3d.SkinViewer({ canvas, width: box.clientWidth || 300, height: box.clientHeight || 380 });
  v.fov = 40;
  v.zoom = 0.86;
  v.globalLight.intensity = 2.6;
  v.cameraLight.intensity = 0.7;
  v.controls.enableZoom = true;
  v.controls.enablePan = false;
  v.playerObject.rotation.y = -0.45;
  v.animation = new skinview3d.IdleAnimation();
  sk.viewer = v;
  return v;
}

function skShow(url, slim) {
  const v = skViewer();
  if (!v) return;
  const key = url + (slim ? "|slim" : "|wide");
  if (sk.shown === key) return;
  sk.shown = key;
  $("sk-loading").classList.remove("off");
  const p = url ? v.loadSkin(url, { model: slim ? "slim" : "default" }) : v.loadSkin(null);
  Promise.resolve(p).finally(() => $("sk-loading").classList.add("off"));
}

function skSetAnim(name) {
  const v = skViewer();
  if (!v) return;
  document.querySelectorAll("#dlg-skins [data-anim]").forEach((b) => b.classList.toggle("on", b.dataset.anim === name));
  v.autoRotate = name === "spin";
  v.autoRotateSpeed = 2.4;
  v.animation = name === "walk" ? new skinview3d.WalkingAnimation() : name === "run" ? new skinview3d.RunningAnimation() : new skinview3d.IdleAnimation();
  if (name === "run") v.animation.speed = 0.9;
}

// ---------- screen ----------

async function openSkins(key) {
  const list = skAccounts();
  if (!list.length) return toast("Add an account first", "Skins belong to an account.");
  sk.key = list.some((a) => a.key === key) ? key : list[0].key;
  sk.sel = null;
  sk.acc = null;
  const dlg = $("dlg-skins");
  if (!dlg.open) dlg.showModal();
  skViewer();
  if (sk.viewer) sk.viewer.setSize($("sk-view").clientWidth, $("sk-view").clientHeight);
  skRenderAccount();
  skRenderGrid();
  sk.lib = await call("skin_library", {}).catch(() => []);
  skRenderGrid();
  await skLoadAccount();
}

async function skLoadAccount() {
  const key = sk.key;
  sk.acc = null;
  $("sk-capes-wrap").classList.add("hidden");
  $("sk-sub").textContent = "Checking what you wear…";
  $("sk-loading").classList.remove("off");
  skRenderAccount();
  try {
    const acc = await call("skin_account", { key }, { quiet: true });
    if (sk.key !== key) return;
    sk.acc = acc;
  } catch (e) {
    if (sk.key !== key) return;
    sk.acc = { mode: skModeOf(key), error: String(e), data_url: "", variant: "classic", capes: [], hash: "" };
  }
  skAfterAccount();
}

// Before the server answers: offline accounts get Mikraze skins, the rest real ones.
function skModeOf(key) {
  const a = skAccounts().find((x) => x.key === key);
  return a && (a.label === "Offline" || a.label === "Offline · Prism") ? "mikraze" : "real";
}

function skAfterAccount() {
  const a = sk.acc;
  const mode = a?.mode || skModeOf(sk.key);
  $("sk-sub").innerHTML = a?.error
    ? `<span class="sk-err">${esc(a.error)}</span>`
    : mode === "real"
      ? "Your <b>real Minecraft skin</b>: everyone sees it, on every server."
      : "A <b>Mikraze skin</b> for this offline account: every Mikraze player sees it in game.";
  $("sk-reset").textContent = mode === "real" ? "Back to default skin" : "Remove Mikraze skin";
  // Wearing something from the library? Select it.
  const worn = a?.hash && sk.lib.find((s) => s.hash === a.hash);
  if (!sk.sel && worn) sk.sel = worn.id;
  if (sk.sel) {
    const s = sk.lib.find((x) => x.id === sk.sel);
    if (s) sk.arms = worn && worn.id === s.id ? a.variant : s.variant;
  } else if (a) sk.arms = a.variant || "classic";
  skRenderArms();
  skRenderPreview();
  skRenderGrid();
  skRenderCapes();
  skRenderAccount();
  skRenderButtons();
}

function skRenderAccount() {
  const a = skAccounts().find((x) => x.key === sk.key);
  const mode = sk.acc?.mode || skModeOf(sk.key);
  $("sk-acc").innerHTML = a
    ? `<span class="acc-head">${head(a.key)}</span><span>${esc(a.name)}<small>${mode === "real" ? "Real skin" : "Mikraze skin"}</small></span><span class="chev">▾</span>`
    : "";
  paintHeads($("sk-acc"));
}

function skRenderPreview() {
  const s = sk.lib.find((x) => x.id === sk.sel);
  // Nothing custom on: show the default skin the account has in game (from the switcher).
  const url = s ? s.data_url : sk.acc?.data_url || state.skins[sk.key]?.data_url || "";
  skShow(url, sk.arms === "slim");
  const worn = sk.acc?.hash && s && s.hash === sk.acc.hash && sk.arms === sk.acc.variant;
  $("sk-tag").textContent = !s ? (sk.acc?.data_url ? "Wearing now" : sk.acc ? "Default skin" : "") : worn ? "Wearing now" : "Preview";
  const cape = sk.acc?.capes?.find((c) => c.active);
  if (sk.viewer) {
    const want = cape?.data_url || "";
    if (sk.viewer._mkzCape !== want) {
      sk.viewer._mkzCape = want;
      sk.viewer.loadCape(want || null);
    }
  }
}

function skRenderArms() {
  document.querySelectorAll("#dlg-skins [data-arms]").forEach((b) => b.classList.toggle("on", b.dataset.arms === sk.arms));
}

function skRenderButtons() {
  const s = sk.lib.find((x) => x.id === sk.sel);
  const worn = s && sk.acc?.hash === s.hash && sk.acc?.variant === sk.arms;
  const wear = $("sk-wear");
  wear.disabled = sk.busy || !s || !!worn || !sk.acc || !!sk.acc.error;
  wear.textContent = sk.busy ? "Working…" : worn ? "You're wearing this" : s ? "Wear this skin" : "Pick a skin from your library";
  $("sk-reset").disabled = sk.busy || !sk.acc || !!sk.acc.error || !sk.acc.data_url;
}

function skRenderGrid() {
  const grid = $("sk-grid");
  $("sk-count").textContent = sk.lib.length || "";
  if (!sk.lib.length) {
    grid.innerHTML = `<div class="sk-empty">No skins saved yet.<br>Add a skin file, drop one here, or copy any player's skin by name.</div>`;
    return;
  }
  grid.innerHTML = sk.lib
    .map((s) => `<div class="sk-card ${s.id === sk.sel ? "sel" : ""}" data-sk="${esc(s.id)}" title="Double-click the name to rename">
        ${sk.acc?.hash === s.hash ? '<span class="wearing">Wearing</span>' : ""}
        <button class="sk-x" data-sk-del="${esc(s.id)}" title="Delete ${esc(s.name)}">✕</button>
        <canvas width="16" height="32" data-front="${esc(s.id)}"></canvas>
        <span class="nm" data-sk-name="${esc(s.id)}">${esc(s.name)}</span>
        <span class="arm">${s.variant === "slim" ? "Slim" : "Classic"}</span>
      </div>`)
    .join("");
  grid.querySelectorAll("canvas[data-front]").forEach((c) => {
    const s = sk.lib.find((x) => x.id === c.dataset.front);
    if (s) skDrawFront(c, s.data_url, s.variant === "slim");
  });
}

function skRenderCapes() {
  const capes = sk.acc?.capes || [];
  const wrap = $("sk-capes-wrap");
  wrap.classList.toggle("hidden", sk.acc?.mode !== "real" || !capes.length);
  if (wrap.classList.contains("hidden")) return;
  const none = !capes.some((c) => c.active);
  $("sk-capes").innerHTML =
    `<div class="sk-cape ${none ? "on" : ""}" data-cape=""><span class="none">⦸</span><span>No cape</span></div>` +
    capes.map((c) => `<div class="sk-cape ${c.active ? "on" : ""}" data-cape="${esc(c.id)}" title="${esc(c.name)}"><canvas width="10" height="16" data-cape-img="${esc(c.id)}"></canvas><span>${esc(c.name)}</span></div>`).join("");
  $("sk-capes").querySelectorAll("canvas[data-cape-img]").forEach((cv) => {
    const c = capes.find((x) => x.id === cv.dataset.capeImg);
    if (c?.data_url) skDrawCape(cv, c.data_url);
  });
}

function skAccountMenu() {
  const m = $("sk-acc-menu");
  if (!m.classList.contains("hidden")) return m.classList.add("hidden");
  m.innerHTML = skAccounts()
    .map((a) => `<button data-sk-acc="${esc(a.key)}"><span style="display:flex;gap:8px;align-items:center"><span class="acc-head" style="width:22px;height:22px">${head(a.key)}</span>${esc(a.name)}</span><span class="tag">${esc(a.label)}</span></button>`)
    .join("");
  paintHeads(m);
  m.classList.remove("hidden");
}

async function skAddFiles(files) {
  let added = 0, last = null;
  for (const f of files) {
    try {
      const { png, slim } = await skReadFile(f);
      const name = f.name.replace(/\.png$/i, "").replace(/[_-]+/g, " ").trim().slice(0, 32) || "Skin";
      last = await call("skin_import", { name, png, variant: slim ? "slim" : "classic" }, { quiet: true });
      added++;
    } catch (e) {
      toast("Couldn't add that skin", String(e.message || e), true);
    }
  }
  if (!added) return;
  sk.lib = await call("skin_library", {});
  sk.sel = last.id;
  sk.arms = sk.lib.find((s) => s.id === last.id)?.variant || "classic";
  skRenderArms();
  skRenderGrid();
  skRenderPreview();
  skRenderButtons();
  toast(added > 1 ? `Added ${added} skins` : `Added ${last.name}`, "Click Wear this skin to put it on.");
}

// Files dropped onto the window (Tauri gives paths, not files).
async function skAddPaths(paths) {
  const files = [];
  for (const p of paths.slice(0, 20)) {
    try {
      const b64 = await call("read_skin_file", { path: p }, { quiet: true });
      const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      files.push(new File([bytes], p.split(/[\\/]/).pop(), { type: "image/png" }));
    } catch (e) {
      toast("Couldn't add that skin", String(e), true);
    }
  }
  if (files.length) await skAddFiles(files);
}

async function skWear() {
  const s = sk.lib.find((x) => x.id === sk.sel);
  if (!s || sk.busy) return;
  sk.busy = true;
  skRenderButtons();
  const key = sk.key;
  try {
    if (s.variant !== sk.arms) {
      await call("skin_update", { id: s.id, name: null, variant: sk.arms }, { quiet: true });
      s.variant = sk.arms;
    }
    const acc = await call("skin_apply", { key, id: s.id, variant: sk.arms });
    if (sk.key === key) sk.acc = acc;
    state.skins[key] = { data_url: acc.data_url || s.data_url, default_name: "" };
    paintHeads();
    const mode = acc.mode;
    toast(`${acc.name} is wearing ${s.name}`, mode === "real" ? "Everyone sees it now. Already in a game? Rejoin the server to see it yourself." : "Mikraze players see it in game within about two minutes.");
  } catch {}
  sk.busy = false;
  skAfterAccount();
}

async function skReset() {
  const mode = sk.acc?.mode;
  const name = skAccounts().find((a) => a.key === sk.key)?.name || "this account";
  if (!(await ask(mode === "real" ? "Back to the default skin?" : "Remove the Mikraze skin?", mode === "real" ? `${name} goes back to Minecraft's default skin. Your library keeps every skin.` : `${name} shows its normal skin again.`, mode === "real" ? "Use default" : "Remove"))) return;
  sk.busy = true;
  skRenderButtons();
  try {
    sk.acc = await call("skin_reset", { key: sk.key });
    sk.sel = null;
    delete state.skins[sk.key];
    loadSkins();
  } catch {}
  sk.busy = false;
  skAfterAccount();
}

async function skCape(id) {
  if (sk.busy || !sk.acc) return;
  const active = sk.acc.capes.find((c) => c.active)?.id || "";
  if (active === id) return;
  const before = sk.acc.capes.map((c) => c.active);
  sk.acc.capes.forEach((c) => (c.active = c.id === id)); // show it right away
  skRenderCapes();
  skRenderPreview();
  try {
    sk.acc = await call("skin_cape", { key: sk.key, cape: id || null });
  } catch {
    sk.acc.capes.forEach((c, i) => (c.active = before[i]));
  }
  skRenderCapes();
  skRenderPreview();
}

function skRename(el) {
  const id = el.dataset.skName;
  el.contentEditable = "true";
  el.focus();
  document.getSelection().selectAllChildren(el);
  const done = async (save) => {
    el.contentEditable = "false";
    el.onblur = el.onkeydown = null;
    const s = sk.lib.find((x) => x.id === id);
    const name = el.textContent.trim().slice(0, 32);
    if (!save || !name || !s || name === s.name) return (el.textContent = s?.name || "");
    s.name = name;
    await call("skin_update", { id, name, variant: null }).catch(() => {});
  };
  el.onblur = () => done(true);
  el.onkeydown = (e) => {
    if (e.key === "Enter") { e.preventDefault(); el.blur(); }
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); done(false); }
  };
}

document.addEventListener("DOMContentLoaded", () => {
  const dlg = $("dlg-skins");
  $("sk-close").onclick = () => dlg.close();
  dlg.addEventListener("close", () => {
    $("sk-acc-menu").classList.add("hidden");
    if (sk.viewer) sk.viewer.animation = new skinview3d.IdleAnimation();
  });
  $("sk-acc").onclick = (e) => { e.stopPropagation(); skAccountMenu(); };
  $("sk-acc-menu").onclick = (e) => {
    const b = e.target.closest("[data-sk-acc]");
    if (!b) return;
    $("sk-acc-menu").classList.add("hidden");
    if (b.dataset.skAcc === sk.key) return;
    sk.key = b.dataset.skAcc;
    sk.sel = null;
    skLoadAccount();
  };
  dlg.addEventListener("click", (e) => {
    if (!e.target.closest(".sk-acc-wrap")) $("sk-acc-menu").classList.add("hidden");
  });
  dlg.querySelectorAll("[data-anim]").forEach((b) => (b.onclick = () => skSetAnim(b.dataset.anim)));
  dlg.querySelectorAll("[data-arms]").forEach((b) => (b.onclick = () => {
    sk.arms = b.dataset.arms;
    skRenderArms();
    skRenderPreview();
    skRenderButtons();
  }));
  $("sk-wear").onclick = skWear;
  $("sk-reset").onclick = skReset;
  $("sk-add").onclick = () => $("sk-file").click();
  $("sk-file").onchange = async (e) => {
    await skAddFiles([...e.target.files]);
    e.target.value = "";
  };
  $("sk-player-form").onsubmit = async (e) => {
    e.preventDefault();
    const player = $("sk-player").value.trim();
    if (!player) return;
    const go = $("sk-player-go");
    go.disabled = true;
    go.textContent = "…";
    try {
      const s = await call("skin_from_player", { player });
      sk.lib = await call("skin_library", {});
      sk.sel = s.id;
      sk.arms = s.variant;
      $("sk-player").value = "";
      skRenderArms();
      skRenderGrid();
      skRenderPreview();
      skRenderButtons();
      toast(`Copied ${s.name}'s skin`, "It's in your library now.");
    } catch {}
    go.disabled = false;
    go.textContent = "Get";
  };
  $("sk-grid").addEventListener("click", async (e) => {
    const del = e.target.closest("[data-sk-del]");
    if (del) {
      e.stopPropagation();
      const s = sk.lib.find((x) => x.id === del.dataset.skDel);
      if (!s || !(await ask(`Delete ${s.name}?`, "It's removed from your library. Accounts wearing it keep it on.", "Delete"))) return;
      await call("skin_delete", { id: s.id }).catch(() => {});
      sk.lib = sk.lib.filter((x) => x.id !== s.id);
      if (sk.sel === s.id) sk.sel = null;
      skRenderGrid();
      skRenderPreview();
      skRenderButtons();
      return;
    }
    if (e.target.closest('[contenteditable="true"]')) return;
    const card = e.target.closest("[data-sk]");
    if (!card) return;
    if (sk.sel === card.dataset.sk) return;
    sk.sel = card.dataset.sk;
    const s = sk.lib.find((x) => x.id === sk.sel);
    sk.arms = sk.acc?.hash === s.hash ? sk.acc.variant : s.variant;
    skRenderArms();
    $("sk-grid").querySelectorAll(".sk-card").forEach((c) => c.classList.toggle("sel", c.dataset.sk === sk.sel));
    skRenderPreview();
    skRenderButtons();
  });
  $("sk-grid").addEventListener("dblclick", (e) => {
    const nm = e.target.closest("[data-sk-name]");
    if (nm) skRename(nm);
  });
  $("sk-capes").addEventListener("click", (e) => {
    const c = e.target.closest("[data-cape]");
    if (c) skCape(c.dataset.cape);
  });
  // Drag skin files onto the window.
  let depth = 0;
  dlg.addEventListener("dragenter", (e) => { if ([...e.dataTransfer.types].includes("Files")) { depth++; dlg.classList.add("dragging"); } });
  dlg.addEventListener("dragleave", () => { if (--depth <= 0) { depth = 0; dlg.classList.remove("dragging"); } });
  dlg.addEventListener("dragover", (e) => e.preventDefault());
  dlg.addEventListener("drop", (e) => {
    e.preventDefault();
    depth = 0;
    dlg.classList.remove("dragging");
    const files = [...(e.dataTransfer?.files || [])];
    if (files.length) skAddFiles(files);
  });
});
