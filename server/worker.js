// Mikraze code server (Cloudflare Worker + KV).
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

export default {
  async fetch(request, env) {
    const { pathname } = new URL(request.url);
    try {
      if (request.method === "GET" && pathname === "/") return json({ ok: true, service: "mikraze-codes" });
      if (request.method !== "POST") return json({ ok: false, message: "Use POST." }, 405);
      if (pathname.startsWith("/admin/")) return admin(request, env, pathname);
      const body = await request.json().catch(() => ({}));
      if (pathname === "/activate") return verify(env, body, true);
      if (pathname === "/check") return verify(env, body, false);
      return json({ ok: false, message: "Not found." }, 404);
    } catch (e) {
      return json({ ok: false, message: "Server error." }, 500);
    }
  },
};
