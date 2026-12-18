// Mikraze code server (Cloudflare Worker + KV).
export { Social } from "./social.js";
// Testers redeem a code once; it gets locked to their PC. The owner can list, create,
// revoke, reset and delete codes. Owner calls must be signed with the owner's private
// key, which never leaves the owner's PC; this server only knows the public key.

// Public half of the owner's Mikraze activation key (safe to publish). Can be overridden
// with an OWNER_PUBKEY variable in the Worker settings.
const OWNER_PUBKEY = "39c6db12d270e2d9a7de1b9098a016738622878c177295f2824201c44593162d";

const SEEN_EVERY_MS = 10 * 60 * 1000;

const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"; // no I, L, O, U

const json = (data, status = 200) =>
  new Response(JSON.stringify(data), {
    status,
    headers: { "content-type": "application/json", "cache-control": "no-store" },
  });

function newCode() {
  const bytes = crypto.getRandomValues(new Uint8Array(12));
  const chars = [...bytes].map((b) => ALPHABET[b % 32]).join("");
  return `MKZ-${chars.slice(0, 4)}-${chars.slice(4, 8)}-${chars.slice(8, 12)}`;
}

/** Accepts codes typed loosely: lower case, spaces, missing dashes, O for 0. */
function normalize(input) {
  const clean = String(input || "")
    .toUpperCase()
    .replace(/[^A-Z0-9]/g, "")
    .replace(/^MKZ/, "")
    .replace(/O/g, "0")
    .replace(/[IL]/g, "1");
  if (clean.length !== 12 || [...clean].some((c) => !ALPHABET.includes(c))) return null;
  return `MKZ-${clean.slice(0, 4)}-${clean.slice(4, 8)}-${clean.slice(8, 12)}`;
}

const validDevice = (d) => typeof d === "string" && /^[0-9A-Z]{4}(-[0-9A-Z]{4}){3}$/.test(d);

async function load(env, code) {
  return env.CODES.get(`code:${code}`, "json");
}
async function save(env, code, rec) {
  await env.CODES.put(`code:${code}`, JSON.stringify(rec));
}

const hexBytes = (h) => new Uint8Array((h.match(/../g) || []).map((x) => parseInt(x, 16)));
const b64Bytes = (b) => Uint8Array.from(atob(b.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));

/**
 * Owner actions are signed on the owner's PC with the Mikraze activation key (Ed25519).
 * Signed message: "<unix ms>\n<path>\n<raw body>". Only the public key lives here.
 */
async function isOwner(request, env, path, raw) {
  const ts = request.headers.get("x-mikraze-ts") || "";
  const sig = request.headers.get("x-mikraze-sig") || "";
  if (!/^\d{13}$/.test(ts) || !sig) return false;
  if (Math.abs(Date.now() - Number(ts)) > 5 * 60 * 1000) return false;
  try {
    const key = await crypto.subtle.importKey("raw", hexBytes((env.OWNER_PUBKEY || OWNER_PUBKEY).trim()), { name: "Ed25519" }, false, ["verify"]);
    return await crypto.subtle.verify("Ed25519", key, b64Bytes(sig), new TextEncoder().encode([ts, path, raw].join(String.fromCharCode(10))));
  } catch {
    return false;
  }
}

/** Shared by activate and check: is this code usable on this PC? */
async function verify(env, body, bind) {
  const code = normalize(body.code);
  const device = body.device;
  if (!code || !validDevice(device)) return json({ ok: false, reason: "bad_request", message: "That isn't a Mikraze code." }, 400);
  const rec = await load(env, code);
  if (!rec) return json({ ok: false, reason: "unknown", message: "This code doesn't exist." }, 404);
  if (rec.revoked) return json({ ok: false, reason: "revoked", message: "This code has been turned off by the owner." }, 403);
  if (rec.device && rec.device !== device)
    return json({ ok: false, reason: "other_pc", message: "This code is already in use on another PC." }, 409);
  const now = Date.now();
  let changed = false;
  if (!rec.device) {
    if (!bind) return json({ ok: false, reason: "not_activated", message: "Activate this code first." }, 409);
    rec.device = device;
    rec.activated_at = now;
    changed = true;
  }
  // Launchers check every minute. Only write "last online" every 10 minutes (or when something
  // changed) to stay far inside Cloudflare's free write limit.
  const version = String(body.version || "").slice(0, 20);
  if (changed || version !== rec.version || !rec.last_seen || now - rec.last_seen > SEEN_EVERY_MS) {
    rec.last_seen = now;
    rec.version = version;
    await save(env, code, rec);
  }
  return json({ ok: true, code, name: rec.name });
}

async function admin(request, env, path) {
  const raw = await request.text();
  if (!(await isOwner(request, env, path, raw))) return json({ ok: false, message: "Not allowed." }, 401);
  let body = {};
  try { body = raw ? JSON.parse(raw) : {}; } catch {}

  if (path === "/admin/ping") return json({ ok: true });

  if (path === "/admin/list") {
    const out = [];
    let cursor;
    do {
      const page = await env.CODES.list({ prefix: "code:", cursor });
      for (const k of page.keys) {
        const rec = await env.CODES.get(k.name, "json");
        if (rec) out.push({ code: k.name.slice(5), ...rec });
      }
      cursor = page.list_complete ? undefined : page.cursor;
    } while (cursor);
    out.sort((a, b) => b.created - a.created);
    return json({ ok: true, codes: out });
  }

  if (path === "/admin/create") {
    const name = String(body.name || "").trim().slice(0, 40);
    if (!name) return json({ ok: false, message: "Give the code a name (who it's for)." }, 400);
    let code;
    do code = newCode();
    while (await load(env, code));
    const rec = { name, created: Date.now(), device: null, activated_at: null, last_seen: null, revoked: false, version: "" };
    await save(env, code, rec);
    return json({ ok: true, code, ...rec });
  }

  const code = normalize(body.code);
  const rec = code && (await load(env, code));
  if (!rec) return json({ ok: false, message: "Code not found." }, 404);

  if (path === "/admin/revoke" || path === "/admin/restore") {
    rec.revoked = path === "/admin/revoke";
    await save(env, code, rec);
    return json({ ok: true, code, ...rec });
  }
  if (path === "/admin/reset") {
    rec.device = null;
    rec.activated_at = null;
    await save(env, code, rec);
    return json({ ok: true, code, ...rec });
  }
  if (path === "/admin/delete") {
    await env.CODES.delete(`code:${code}`);
    return json({ ok: true, code });
  }
  return json({ ok: false, message: "Unknown admin action." }, 404);
}


// ---------------------------------------------------------------- cosmetics
// Mikraze players pick cosmetics in game. Only other Mikraze players see them: their clients
// download the list below and draw them. The launcher trades its code (or the owner's
// signature) for a cosmetics token and hands it to the game.

const TOKEN_TTL = 60 * 24 * 3600; // seconds
const MAX_ACCOUNTS = 6; // Minecraft accounts one code can dress
const UUID_RE = /^[0-9a-f]{32}$/;
const ITEM_RE = /^[a-z0-9_]{1,24}$/;
const SLOTS = ["cape", "hat", "wings", "pet", "aura", "trail", "badge"];

const cleanUuid = (u) => String(u || "").toLowerCase().replace(/-/g, "");

async function newToken(env, who) {
  const bytes = crypto.getRandomValues(new Uint8Array(24));
  const token = [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
  await env.CODES.put(`tok:${token}`, JSON.stringify({ who, created: Date.now() }), { expirationTtl: TOKEN_TTL });
  return token;
}

/** The code (or "owner") behind a token, or null when the token or its code is no longer valid. */
async function tokenOwner(env, token) {
  if (!/^[0-9a-f]{48}$/.test(String(token || ""))) return null;
  const t = await env.CODES.get(`tok:${token}`, "json");
  if (!t) return null;
  if (t.who === "owner") return "owner";
  const rec = await load(env, t.who);
  if (!rec || rec.revoked || !rec.device) return null;
  return t.who;
}

async function cosToken(request, env, raw) {
  let body = {};
  try { body = raw ? JSON.parse(raw) : {}; } catch {}
  if (request.headers.get("x-mikraze-sig")) {
    if (!(await isOwner(request, env, "/cos/token", raw))) return json({ ok: false, message: "Not allowed." }, 401);
    return json({ ok: true, token: await newToken(env, "owner") });
  }
  const code = normalize(body.code);
  if (!code || !validDevice(body.device)) return json({ ok: false, message: "Bad request." }, 400);
  const rec = await load(env, code);
  if (!rec || rec.revoked || rec.device !== body.device) return json({ ok: false, message: "This code can't be used here." }, 403);
  return json({ ok: true, token: await newToken(env, code) });
}

async function loadIndex(env) {
  return (await env.CODES.get("cos:index", "json")) || {};
}

function cleanCosmetics(c) {
  const out = {};
  for (const slot of SLOTS) {
    const v = c && c[slot];
    if (typeof v === "string" && ITEM_RE.test(v)) out[slot] = v;
  }
  return out;
}

async function cosSave(env, body) {
  const who = await tokenOwner(env, body.token);
  if (!who) return json({ ok: false, reason: "token", message: "Sign in again from the launcher." }, 401);
  const uuid = cleanUuid(body.uuid);
  if (!UUID_RE.test(uuid)) return json({ ok: false, message: "Bad account." }, 400);
  const index = await loadIndex(env);
  const cur = index[uuid];
  if (cur && cur.w !== who) return json({ ok: false, message: "This account's cosmetics belong to another Mikraze user." }, 403);
  if (!cur && Object.values(index).filter((e) => e.w === who).length >= MAX_ACCOUNTS)
    return json({ ok: false, message: `One Mikraze code can dress up to ${MAX_ACCOUNTS} accounts.` }, 403);
  index[uuid] = {
    ...(cur || {}),
    n: String(body.name || "").replace(/[^A-Za-z0-9_]/g, "").slice(0, 16),
    c: cleanCosmetics(body.cosmetics),
    w: who,
    t: Date.now(),
  };
  await env.CODES.put("cos:index", JSON.stringify(index));
  return json({ ok: true });
}

async function cosAll(env) {
  const index = await env.CODES.get("cos:index", { type: "json", cacheTtl: 60 }) || {};
  const users = {};
  for (const [uuid, e] of Object.entries(index)) {
    users[uuid] = { n: e.n, c: e.c };
    if (e.s) { users[uuid].s = e.s; users[uuid].sv = e.sv || "classic"; }
  }
  return new Response(JSON.stringify({ ok: true, users }), {
    headers: { "content-type": "application/json", "cache-control": "public, max-age=30" },
  });
}

/**
 * Mikraze skins, for offline accounts only (version-3 UUIDs), so nobody can cover up a real player's
 * skin. The PNG lives under skin:<uuid>; the index carries its short hash so games know to fetch it.
 */
const isOfflineUuid = (u) => UUID_RE.test(u) && u[12] === "3";

function pngSize(bytes) {
  const sig = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
  if (bytes.length < 24 || sig.some((b, i) => bytes[i] !== b)) return null;
  const dv = new DataView(bytes.buffer, bytes.byteOffset);
  return [dv.getUint32(16), dv.getUint32(20)];
}

async function skinSave(env, body, remove) {
  const who = await tokenOwner(env, body.token);
  if (!who) return json({ ok: false, reason: "token", message: "Sign in again from the launcher." }, 401);
  const uuid = cleanUuid(body.uuid);
  if (!isOfflineUuid(uuid)) return json({ ok: false, message: "Mikraze skins are for offline accounts. Microsoft accounts change their real skin." }, 400);
  const index = await loadIndex(env);
  const cur = index[uuid];
  if (cur && cur.w !== who) return json({ ok: false, message: "This account belongs to another Mikraze user." }, 403);
  if (remove) {
    if (cur) { delete cur.s; delete cur.sv; await env.CODES.put("cos:index", JSON.stringify(index)); }
    await env.CODES.delete(`skin:${uuid}`);
    return json({ ok: true });
  }
  let bytes;
  try { bytes = Uint8Array.from(atob(String(body.png || "")), (c) => c.charCodeAt(0)); } catch { bytes = new Uint8Array(); }
  const size = pngSize(bytes);
  if (!size || bytes.length > 65536 || size[0] !== 64 || size[1] !== 64) return json({ ok: false, message: "A skin must be a 64×64 PNG." }, 400);
  if (!cur && Object.values(index).filter((e) => e.w === who).length >= MAX_ACCOUNTS)
    return json({ ok: false, message: `One Mikraze code can dress up to ${MAX_ACCOUNTS} accounts.` }, 403);
  const hash = [...new Uint8Array(await crypto.subtle.digest("SHA-1", bytes))].map((b) => b.toString(16).padStart(2, "0")).join("").slice(0, 16);
  const variant = body.variant === "slim" ? "slim" : "classic";
  await env.CODES.put(`skin:${uuid}`, bytes, { metadata: { v: variant, h: hash } });
  index[uuid] = {
    ...(cur || { c: {} }),
    n: String(body.name || (cur && cur.n) || "").replace(/[^A-Za-z0-9_]/g, "").slice(0, 16),
    w: who,
    t: Date.now(),
    s: hash,
    sv: variant,
  };
  await env.CODES.put("cos:index", JSON.stringify(index));
  return json({ ok: true, hash });
}

async function skinGet(env, uuid) {
  uuid = cleanUuid(uuid);
  if (!isOfflineUuid(uuid)) return json({ ok: false, message: "Not found." }, 404);
  const { value, metadata } = await env.CODES.getWithMetadata(`skin:${uuid}`, { type: "arrayBuffer", cacheTtl: 60 });
  if (!value) return json({ ok: false, message: "No Mikraze skin." }, 404);
  return new Response(value, {
    headers: {
      "content-type": "image/png",
      "x-skin-variant": (metadata && metadata.v) || "classic",
      "x-skin-hash": (metadata && metadata.h) || "",
      "access-control-expose-headers": "x-skin-variant, x-skin-hash",
      "cache-control": "public, max-age=30",
    },
  });
}

/** Live room: everyone on the same Minecraft server shares one, so emotes show up right away. */
async function live(request, env, url) {
  if (request.headers.get("upgrade") !== "websocket") return json({ ok: false, message: "WebSocket only." }, 426);
  if (!env.LIVE) return json({ ok: false, message: "Live emotes aren't set up on this server." }, 501);
  const room = url.searchParams.get("room") || "";
  const uuid = cleanUuid(url.searchParams.get("uuid"));
  if (!/^[0-9a-f]{16,64}$/.test(room) || !UUID_RE.test(uuid)) return json({ ok: false, message: "Bad request." }, 400);
  const who = await tokenOwner(env, url.searchParams.get("token"));
  if (!who) return json({ ok: false, message: "Not allowed." }, 401);
  const entry = (await env.CODES.get("cos:index", { type: "json", cacheTtl: 60 }) || {})[uuid];
  if (entry && entry.w !== who) return json({ ok: false, message: "Not your account." }, 403);
  const stub = env.LIVE.get(env.LIVE.idFromName(room));
  const fwd = new Request(`https://live/room?uuid=${uuid}`, request);
  return stub.fetch(fwd);
}

/** Mikraze Friends: one WebSocket per launcher/game, after checking the player's token. */
async function social(request, env, url) {
  if (request.headers.get("upgrade") !== "websocket") return json({ ok: false, message: "WebSocket only." }, 426);
  if (!env.SOCIAL) return json({ ok: false, message: "Friends aren't set up on this server." }, 501);
  const uuid = cleanUuid(url.searchParams.get("uuid"));
  const name = String(url.searchParams.get("name") || "");
  const client = url.searchParams.get("client") === "game" ? "game" : "launcher";
  if (!UUID_RE.test(uuid) || !/^[A-Za-z0-9_]{1,16}$/.test(name)) return json({ ok: false, message: "Bad request." }, 400);
  const who = await tokenOwner(env, url.searchParams.get("token"));
  if (!who) return json({ ok: false, message: "Not allowed." }, 401);
  // The account must be yours: first Mikraze user to use it owns it (same as cosmetics).
  const index = await loadIndex(env);
  const entry = index[uuid];
  if (entry && entry.w !== who) return json({ ok: false, message: "Not your account." }, 403);
  if (!entry || entry.n !== name) {
    if (!entry && Object.values(index).filter((e) => e.w === who).length >= MAX_ACCOUNTS)
      return json({ ok: false, message: `One Mikraze code can use up to ${MAX_ACCOUNTS} accounts.` }, 403);
    index[uuid] = { n: name, c: entry ? entry.c : { badge: "mikraze" }, w: who, t: Date.now() };
    await env.CODES.put("cos:index", JSON.stringify(index));
  }
  const stub = env.SOCIAL.get(env.SOCIAL.idFromName("global"));
  const q = new URLSearchParams({ uuid, name, who, client });
  return stub.fetch(new Request(`https://social/connect?${q}`, request));
}

const EMOTE_RE = /^[a-z0-9_]{1,24}$/;

/** One per Minecraft server address. Relays emotes between the Mikraze players in it. */
export class Live {
  constructor(state) {
    this.state = state;
  }
  async fetch(request) {
    const uuid = new URL(request.url).searchParams.get("uuid");
    const pair = new WebSocketPair();
    this.state.acceptWebSocket(pair[1]);
    pair[1].serializeAttachment({ uuid, last: 0 });
    return new Response(null, { status: 101, webSocket: pair[0] });
  }
  async webSocketMessage(ws, message) {
    const me = ws.deserializeAttachment() || {};
    let m;
    try { m = JSON.parse(String(message)); } catch { return; }
    const now = Date.now();
    if (now - (me.last || 0) < 250) return; // a few messages a second at most
    me.last = now;
    ws.serializeAttachment(me);
    let out;
    if (m.t === "emote" && EMOTE_RE.test(String(m.id || ""))) out = { t: "emote", u: me.uuid, id: m.id };
    else if (m.t === "stop") out = { t: "stop", u: me.uuid };
    else if (m.t === "cos") out = { t: "cos", u: me.uuid };
    else return;
    const text = JSON.stringify(out);
    for (const other of this.state.getWebSockets()) {
      if (other !== ws) {
        try { other.send(text); } catch {}
      }
    }
  }
  async webSocketClose(ws, code) {
    try { ws.close(code, "bye"); } catch {}
  }
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const { pathname } = url;
    try {
      if (request.method === "GET" && pathname === "/") return json({ ok: true, service: "mikraze-codes" });
      if (pathname === "/live") return live(request, env, url);
      if (pathname === "/social") return social(request, env, url);
      if (request.method === "GET" && pathname === "/cos/all") return cosAll(env);
      if (request.method === "GET" && pathname.startsWith("/skin/")) return skinGet(env, pathname.slice(6));
      if (request.method === "POST" && pathname === "/cos/token") return cosToken(request, env, await request.text());
      if (request.method !== "POST") return json({ ok: false, message: "Use POST." }, 405);
      if (pathname.startsWith("/admin/")) return admin(request, env, pathname);
      const body = await request.json().catch(() => ({}));
      if (pathname === "/activate") return verify(env, body, true);
      if (pathname === "/check") return verify(env, body, false);
      if (pathname === "/cos/save") return cosSave(env, body);
      if (pathname === "/skin/save") return skinSave(env, body, false);
      if (pathname === "/skin/remove") return skinSave(env, body, true);
      return json({ ok: false, message: "Not found." }, 404);
    } catch (e) {
      return json({ ok: false, message: "Server error." }, 500);
    }
  },
};
