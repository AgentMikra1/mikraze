// Mikraze Friends: friend requests, friends, blocking, chat and live presence.
//
// One Durable Object ("global") holds everyone, with its own SQLite database. The launcher and
// the game each keep a WebSocket open to it (see /social in worker.js, which checks the
// player's Mikraze token first). Presence lives on the sockets: who is connected, from where
// (launcher or game) and what they're doing (server address, singleplayer, menu).

const MAX_TEXT = 500;
const MAX_FRIENDS = 200;
const HISTORY_PAGE = 60;
const KEEP_MESSAGES = 500; // per conversation
const STATUS_MODES = ["online", "away", "dnd", "invisible"];
const NAME_RE = /^[A-Za-z0-9_]{1,16}$/;
const UUID_RE = /^[0-9a-f]{32}$/;

const pair = (a, b) => (a < b ? [a, b] : [b, a]);
const clean = (s, n) => String(s ?? "").replace(/[\u0000-\u001f\u007f]/g, " ").trim().slice(0, n);

export class Social {
  constructor(ctx, env) {
    this.ctx = ctx;
    this.env = env;
    this.sql = ctx.storage.sql;
    ctx.blockConcurrencyWhile(async () => this.migrate());
  }

  migrate() {
    this.sql.exec(`
      CREATE TABLE IF NOT EXISTS users (uuid TEXT PRIMARY KEY, name TEXT, name_lc TEXT, who TEXT,
        last_seen INTEGER, mode TEXT DEFAULT 'online', status TEXT DEFAULT '', share INTEGER DEFAULT 1);
      CREATE INDEX IF NOT EXISTS users_name ON users(name_lc);
      CREATE TABLE IF NOT EXISTS friends (a TEXT, b TEXT, since INTEGER, PRIMARY KEY (a, b));
      CREATE TABLE IF NOT EXISTS requests (src TEXT, dst TEXT, ts INTEGER, PRIMARY KEY (src, dst));
      CREATE TABLE IF NOT EXISTS blocks (src TEXT, dst TEXT, PRIMARY KEY (src, dst));
      CREATE TABLE IF NOT EXISTS messages (id INTEGER PRIMARY KEY AUTOINCREMENT, a TEXT, b TEXT,
        src TEXT, text TEXT, ts INTEGER);
      CREATE INDEX IF NOT EXISTS messages_pair ON messages(a, b, id);
      CREATE TABLE IF NOT EXISTS reads (uuid TEXT, peer TEXT, last INTEGER, PRIMARY KEY (uuid, peer));
    `);
  }

  // ------------------------------------------------------------ connections

  async fetch(request) {
    const url = new URL(request.url);
    const uuid = url.searchParams.get("uuid");
    const name = url.searchParams.get("name");
    const who = url.searchParams.get("who");
    const client = url.searchParams.get("client") === "game" ? "game" : "launcher";
    if (!UUID_RE.test(uuid || "") || !NAME_RE.test(name || "")) return new Response("Bad request", { status: 400 });
    const now = Date.now();
    this.sql.exec(
      `INSERT INTO users (uuid, name, name_lc, who, last_seen) VALUES (?, ?, ?, ?, ?)
       ON CONFLICT(uuid) DO UPDATE SET name = excluded.name, name_lc = excluded.name_lc, who = excluded.who, last_seen = excluded.last_seen`,
      uuid, name, name.toLowerCase(), who, now);
    const wasOnline = this.online(uuid);
    const ws = new WebSocketPair();
    this.ctx.acceptWebSocket(ws[1], [uuid]);
    ws[1].serializeAttachment({ uuid, client, activity: client === "launcher" ? { kind: "launcher" } : { kind: "menu" }, last: 0 });
    this.send(ws[1], { t: "state", ...this.snapshot(uuid) });
    if (!wasOnline) this.presenceChanged(uuid, true);
    else this.presenceChanged(uuid, false);
    return new Response(null, { status: 101, webSocket: ws[0] });
  }

  async webSocketMessage(ws, raw) {
    const me = ws.deserializeAttachment();
    if (!me) return;
    let m;
    try { m = JSON.parse(String(raw)); } catch { return; }
    const now = Date.now();
    // Chat, requests and invites: a few a second at most. Status updates aren't limited.
    if (["msg", "add", "invite"].includes(m.t)) {
      if (now - (me.last || 0) < 300) return this.send(ws, { t: "error", message: "Slow down a little." });
      me.last = now;
      ws.serializeAttachment(me);
    }
    try {
      await this.handle(ws, me, m, now);
    } catch (e) {
      this.send(ws, { t: "error", message: "Something went wrong on the Mikraze server." });
    }
  }

  async webSocketClose(ws, code) {
    const me = ws.deserializeAttachment();
    try { ws.close(code, "bye"); } catch {}
    if (!me) return;
    this.sql.exec("UPDATE users SET last_seen = ? WHERE uuid = ?", Date.now(), me.uuid);
    // The socket is still listed during this call: check the others.
    const left = this.ctx.getWebSockets(me.uuid).filter((s) => s !== ws);
    this.presenceChanged(me.uuid, left.length === 0, ws);
  }

  async webSocketError(ws) {
    return this.webSocketClose(ws, 1011);
  }

  // ------------------------------------------------------------ messages from clients

  async handle(ws, me, m, now) {
    const u = me.uuid;
    switch (m.t) {
      case "activity": {
        // What the game is doing: { kind: "menu" | "singleplayer" | "server", server, mc, profile }
        const a = m.activity || {};
        const kind = ["menu", "singleplayer", "server", "launcher", "playing"].includes(a.kind) ? a.kind : "menu";
        me.activity = {
          kind,
          server: kind === "server" ? clean(a.server, 80).toLowerCase() : undefined,
          mc: clean(a.mc, 20) || undefined,
          profile: clean(a.profile, 40) || undefined,
          since: now,
        };
        ws.serializeAttachment(me);
        this.presenceChanged(u, false);
        return;
      }
      case "status": {
        const mode = STATUS_MODES.includes(m.mode) ? m.mode : "online";
        const status = clean(m.text, 60);
        const share = m.share === false ? 0 : 1;
        this.sql.exec("UPDATE users SET mode = ?, status = ?, share = ? WHERE uuid = ?", mode, status, share, u);
        this.presenceChanged(u, true);
        return;
      }
      case "add": {
        const name = clean(m.name, 16);
        const target = this.sql.exec("SELECT uuid, name FROM users WHERE name_lc = ? ORDER BY last_seen DESC LIMIT 1", name.toLowerCase()).toArray()[0];
        if (!target) return this.send(ws, { t: "error", message: `Nobody called ${name} uses Mikraze yet. They need to open Mikraze once.` });
        if (target.uuid === u) return this.send(ws, { t: "error", message: "That's you!" });
        if (this.isFriend(u, target.uuid)) return this.send(ws, { t: "error", message: `${target.name} is already your friend.` });
        if (this.count("SELECT COUNT(*) AS n FROM friends WHERE a = ?", u) >= MAX_FRIENDS)
          return this.send(ws, { t: "error", message: `You can have up to ${MAX_FRIENDS} friends.` });
        // They already asked you: that's a yes.
        if (this.count("SELECT COUNT(*) AS n FROM requests WHERE src = ? AND dst = ?", target.uuid, u)) return this.befriend(u, target.uuid);
        // Blocked either way: say nothing, so blocking stays private.
        if (!this.blocked(target.uuid, u)) {
          this.sql.exec("INSERT OR REPLACE INTO requests (src, dst, ts) VALUES (?, ?, ?)", u, target.uuid, now);
          this.sendTo(target.uuid, { t: "request", user: this.card(u, target.uuid) });
        }
        this.sendTo(u, { t: "state", ...this.snapshot(u) });
        this.send(ws, { t: "info", message: `Friend request sent to ${target.name}.` });
        return;
      }
      case "accept": {
        const src = String(m.uuid || "");
        if (!this.count("SELECT COUNT(*) AS n FROM requests WHERE src = ? AND dst = ?", src, u)) return;
        return this.befriend(u, src);
      }
      case "decline": case "cancel": {
        const other = String(m.uuid || "");
        if (m.t === "decline") this.sql.exec("DELETE FROM requests WHERE src = ? AND dst = ?", other, u);
        else this.sql.exec("DELETE FROM requests WHERE src = ? AND dst = ?", u, other);
        this.sendTo(u, { t: "state", ...this.snapshot(u) });
        this.sendTo(other, { t: "state", ...this.snapshot(other) });
        return;
      }
      case "remove": case "block": {
        const other = String(m.uuid || "");
        if (!UUID_RE.test(other)) return;
        this.sql.exec("DELETE FROM friends WHERE (a = ? AND b = ?) OR (a = ? AND b = ?)", u, other, other, u);
        this.sql.exec("DELETE FROM requests WHERE (src = ? AND dst = ?) OR (src = ? AND dst = ?)", u, other, other, u);
        if (m.t === "block") this.sql.exec("INSERT OR IGNORE INTO blocks (src, dst) VALUES (?, ?)", u, other);
        this.sendTo(u, { t: "state", ...this.snapshot(u) });
        this.sendTo(other, { t: "state", ...this.snapshot(other) });
        return;
      }
      case "unblock": {
        this.sql.exec("DELETE FROM blocks WHERE src = ? AND dst = ?", u, String(m.uuid || ""));
        this.sendTo(u, { t: "state", ...this.snapshot(u) });
        return;
      }
      case "msg": {
        const to = String(m.to || "");
        const text = clean(m.text, MAX_TEXT);
        if (!text) return;
        if (!this.isFriend(u, to)) return this.send(ws, { t: "error", message: "You can only message friends." });
        const [a, b] = pair(u, to);
        const id = this.sql.exec("INSERT INTO messages (a, b, src, text, ts) VALUES (?, ?, ?, ?, ?) RETURNING id", a, b, u, text, now).one().id;
        // Keep the last few hundred per conversation.
        this.sql.exec("DELETE FROM messages WHERE a = ? AND b = ? AND id <= ?", a, b, id - KEEP_MESSAGES);
        const msg = { t: "msg", id, from: u, to, text, ts: now, nonce: clean(m.nonce, 40) || undefined };
        this.sendTo(u, msg);
        this.sendTo(to, msg);
        this.markRead(u, to, id);
        return;
      }
      case "history": {
        const peer = String(m.with || "");
        if (!this.isFriend(u, peer)) return;
        const [a, b] = pair(u, peer);
        const before = Number(m.before) || Number.MAX_SAFE_INTEGER;
        const rows = this.sql.exec(
          "SELECT id, src, text, ts FROM messages WHERE a = ? AND b = ? AND id < ? ORDER BY id DESC LIMIT ?",
          a, b, before, HISTORY_PAGE).toArray().reverse();
        this.send(ws, { t: "history", with: peer, messages: rows.map((r) => ({ id: r.id, from: r.src, text: r.text, ts: r.ts })), more: rows.length === HISTORY_PAGE });
        return;
      }
      case "read": {
        const peer = String(m.with || "");
        const last = this.sql.exec("SELECT MAX(id) AS id FROM messages WHERE a = ? AND b = ?", ...pair(u, peer)).one().id || 0;
        this.markRead(u, peer, last);
        this.sendTo(u, { t: "read", with: peer });
        return;
      }
      case "invite": {
        // "Join me": only while you're on a server.
        const to = String(m.to || "");
        if (!this.isFriend(u, to)) return;
        const act = this.activityOf(u);
        if (act.kind !== "server" || !act.server) return this.send(ws, { t: "error", message: "Join a server first, then invite your friends." });
        this.sendTo(to, { t: "invite", from: this.card(u, to), server: act.server, mc: act.mc, ts: now });
        this.send(ws, { t: "info", message: "Invite sent." });
        return;
      }
      case "ping":
        return this.send(ws, { t: "pong" });
      default:
        return;
    }
  }

  // ------------------------------------------------------------ friends

  befriend(u, other) {
    const now = Date.now();
    this.sql.exec("DELETE FROM requests WHERE (src = ? AND dst = ?) OR (src = ? AND dst = ?)", u, other, other, u);
    this.sql.exec("INSERT OR IGNORE INTO friends (a, b, since) VALUES (?, ?, ?)", u, other, now);
    this.sql.exec("INSERT OR IGNORE INTO friends (a, b, since) VALUES (?, ?, ?)", other, u, now);
    this.sendTo(u, { t: "state", ...this.snapshot(u) });
    this.sendTo(other, { t: "state", ...this.snapshot(other) });
    this.sendTo(other, { t: "accepted", user: this.card(u, other) });
  }

  isFriend(a, b) { return !!this.count("SELECT COUNT(*) AS n FROM friends WHERE a = ? AND b = ?", a, b); }
  blocked(src, dst) { return !!this.count("SELECT COUNT(*) AS n FROM blocks WHERE src = ? AND dst = ?", src, dst); }
  count(q, ...args) { return this.sql.exec(q, ...args).one().n; }

  markRead(u, peer, id) {
    this.sql.exec(
      "INSERT INTO reads (uuid, peer, last) VALUES (?, ?, ?) ON CONFLICT(uuid, peer) DO UPDATE SET last = MAX(last, excluded.last)",
      u, peer, id);
  }

  // ------------------------------------------------------------ presence

  online(uuid) { return this.ctx.getWebSockets(uuid).length > 0; }

  /** What the player is doing: the game's report wins over the launcher's. */
  activityOf(uuid, except) {
    let best = null;
    for (const s of this.ctx.getWebSockets(uuid)) {
      if (s === except) continue;
      const a = s.deserializeAttachment();
      if (!a) continue;
      if (a.client === "game") return a.activity || { kind: "menu" };
      best = best || a.activity;
    }
    return best || { kind: "offline" };
  }

  /** How `uuid` looks to `viewer` (a friend, or someone with a request). */
  card(uuid, viewer, except) {
    const u = this.sql.exec("SELECT uuid, name, last_seen, mode, status, share FROM users WHERE uuid = ?", uuid).toArray()[0];
    if (!u) return null;
    const connected = this.ctx.getWebSockets(uuid).some((s) => s !== except);
    const visible = connected && u.mode !== "invisible";
    let activity = visible ? this.activityOf(uuid, except) : { kind: "offline" };
    if (activity.kind === "server" && !u.share) activity = { kind: "server", hidden: true, mc: activity.mc };
    const out = {
      uuid: u.uuid,
      name: u.name,
      online: visible,
      mode: visible ? u.mode : "offline",
      status: u.status || "",
      activity,
      lastSeen: visible ? null : u.last_seen,
    };
    if (viewer) {
      const [a, b] = pair(uuid, viewer);
      const read = this.sql.exec("SELECT last FROM reads WHERE uuid = ? AND peer = ?", viewer, uuid).toArray()[0]?.last || 0;
      out.unread = this.count("SELECT COUNT(*) AS n FROM messages WHERE a = ? AND b = ? AND id > ? AND src = ?", a, b, read, uuid);
      const last = this.sql.exec("SELECT text, ts, src FROM messages WHERE a = ? AND b = ? ORDER BY id DESC LIMIT 1", a, b).toArray()[0];
      if (last) out.last = { text: last.text.slice(0, 80), ts: last.ts, mine: last.src === viewer };
    }
    return out;
  }

  snapshot(uuid) {
    const me = this.sql.exec("SELECT uuid, name, mode, status, share FROM users WHERE uuid = ?", uuid).toArray()[0];
    const friends = this.sql.exec("SELECT b FROM friends WHERE a = ?", uuid).toArray().map((r) => this.card(r.b, uuid)).filter(Boolean);
    const incoming = this.sql.exec("SELECT src, ts FROM requests WHERE dst = ? ORDER BY ts DESC", uuid).toArray()
      .filter((r) => !this.blocked(uuid, r.src)).map((r) => ({ ...this.card(r.src), ts: r.ts }));
    const outgoing = this.sql.exec("SELECT dst, ts FROM requests WHERE src = ? ORDER BY ts DESC", uuid).toArray()
      .map((r) => ({ uuid: r.dst, name: this.sql.exec("SELECT name FROM users WHERE uuid = ?", r.dst).toArray()[0]?.name || "?", ts: r.ts }));
    const blocked = this.sql.exec("SELECT dst FROM blocks WHERE src = ?", uuid).toArray()
      .map((r) => ({ uuid: r.dst, name: this.sql.exec("SELECT name FROM users WHERE uuid = ?", r.dst).toArray()[0]?.name || "?" }));
    return {
      me: me ? { uuid: me.uuid, name: me.name, mode: me.mode, status: me.status, share: !!me.share, activity: this.activityOf(uuid) } : null,
      friends,
      incoming,
      outgoing,
      blocked,
    };
  }

  /** Tell everyone who can see `uuid` (friends, and the player's own sockets) how they look now. */
  presenceChanged(uuid, notifyOnline, except) {
    const friends = this.sql.exec("SELECT b FROM friends WHERE a = ?", uuid).toArray();
    for (const f of friends) {
      const card = this.card(uuid, f.b, except);
      if (card) this.sendTo(f.b, { t: "presence", user: card });
    }
    const me = this.sql.exec("SELECT uuid, name, mode, status, share FROM users WHERE uuid = ?", uuid).toArray()[0];
    if (me) this.sendTo(uuid, { t: "me", me: { uuid, name: me.name, mode: me.mode, status: me.status, share: !!me.share, activity: this.activityOf(uuid, except) } }, except);
  }

  // ------------------------------------------------------------ sending

  send(ws, obj) {
    try { ws.send(JSON.stringify(obj)); } catch {}
  }

  sendTo(uuid, obj, except) {
    const text = JSON.stringify(obj);
    for (const s of this.ctx.getWebSockets(uuid)) {
      if (s === except) continue;
      try { s.send(text); } catch {}
    }
  }
}
