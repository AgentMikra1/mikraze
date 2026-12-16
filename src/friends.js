// Mikraze Friends: friends list, requests, chat, presence, join / invite.
// Talks to the Mikraze server through the launcher backend ("social" events, social_send).

const Friends = (() => {
  const S = {
    status: { state: "connecting", message: "" },
    me: null,
    friends: [],
    incoming: [],
    outgoing: [],
    blocked: [],
    chats: {}, // uuid -> { messages: [], more: true, loaded: false }
    open: null, // uuid of the open chat
    pending: {}, // nonce -> message not confirmed yet
    skinsAsked: new Set(),
    lastAccount: null,
    playing: null, // { id, mc, name } of a game the launcher started
    editingStatus: false,
  };

  const MODES = { online: "Online", away: "Away", dnd: "Do not disturb", invisible: "Invisible" };
  const send = (msg) => call("social_send", { msg }, { quiet: true }).catch(() => false);
  const friend = (uuid) => S.friends.find((f) => f.uuid === uuid);
  const key = (uuid) => "friend:" + uuid;

  // ------------------------------------------------------------ text helpers

  function ago(ts) {
    if (!ts) return "";
    const s = Math.max(0, (Date.now() - ts) / 1000);
    if (s < 60) return "just now";
    if (s < 3600) return `${Math.floor(s / 60)} min ago`;
    if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
    const d = Math.floor(s / 86400);
    return d === 1 ? "yesterday" : `${d} days ago`;
  }

  function activityText(f) {
    const a = f.activity || {};
    if (!f.online) return f.lastSeen ? `Last seen ${ago(f.lastSeen)}` : "Offline";
    switch (a.kind) {
      case "server": return a.hidden ? "Playing on a server" : `On ${a.server}`;
      case "singleplayer": return "Playing singleplayer";
      case "menu": return "In the game menu";
      case "playing": return `Playing Minecraft${a.mc ? " " + a.mc : ""}`;
      default: return "In the Mikraze launcher";
    }
  }

  const inGame = (f) => f.online && ["server", "singleplayer", "menu", "playing"].includes(f.activity?.kind);
  const dot = (f) => (!f.online ? "off" : f.mode === "dnd" ? "dnd" : f.mode === "away" ? "away" : inGame(f) ? "game" : "on");
  const unreadTotal = () => S.friends.reduce((n, f) => n + (f.unread || 0), 0);

  function badge() {
    const n = unreadTotal() + S.incoming.length;
    const el = $("friends-count");
    el.textContent = n > 99 ? "99+" : n;
    el.classList.toggle("hidden", n === 0);
  }

  // ------------------------------------------------------------ skins

  async function loadSkins() {
    const want = [...S.friends, ...S.incoming, S.me].filter(Boolean).map((f) => f.uuid).filter((u) => !S.skinsAsked.has(u));
    if (!want.length) return;
    want.forEach((u) => S.skinsAsked.add(u));
    try {
      const list = await call("friend_skins", { uuids: want }, { quiet: true });
      for (const e of list) if (e.skin) state.skins[key(e.uuid)] = e.skin;
      paintHeads($("friends-view"));
    } catch {}
  }

  // ------------------------------------------------------------ server events

  function onEvent(m) {
    // Anything from the server means we're connected.
    if (S.status.state !== "online") S.status = { ...S.status, state: "online", message: "" };
    switch (m.t) {
      case "state":
        S.me = m.me;
        S.friends = m.friends || [];
        S.incoming = m.incoming || [];
        S.outgoing = m.outgoing || [];
        S.blocked = m.blocked || [];
        if (S.open && !friend(S.open)) S.open = null;
        loadSkins();
        render();
        if (S.playing) reportActivity();
        break;
      case "me":
        S.me = m.me;
        renderMe();
        renderChatHead();
        break;
      case "presence": {
        const i = S.friends.findIndex((f) => f.uuid === m.user.uuid);
        if (i < 0) break;
        const before = S.friends[i];
        S.friends[i] = { ...before, ...m.user, unread: before.unread, last: before.last };
        if (!before.online && m.user.online && notifyOk()) toast(`${m.user.name} is online`, activityText(m.user), false, { label: "Chat", run: () => openChat(m.user.uuid) });
        else if (before.online && m.user.activity?.kind === "server" && !m.user.activity.hidden
          && (before.activity?.kind !== "server" || before.activity.server !== m.user.activity.server) && notifyOk())
          toast(`${m.user.name} joined ${m.user.activity.server}`, "", false, { label: "Join", run: () => join(m.user.uuid) });
        renderList();
        if (S.open === m.user.uuid) renderChatHead();
        break;
      }
      case "msg": onMessage(m); break;
      case "history": {
        const c = chat(m.with);
        const known = new Set(c.messages.map((x) => x.id));
        c.messages = [...m.messages.filter((x) => !known.has(x.id)), ...c.messages];
        c.more = m.more;
        c.loaded = true;
        if (S.open === m.with) renderMessages(m.messages.length && c.messages.length > m.messages.length ? "keep" : "bottom");
        break;
      }
      case "read": {
        const f = friend(m.with);
        if (f) f.unread = 0;
        renderList();
        break;
      }
      case "request":
        if (!S.incoming.some((r) => r.uuid === m.user.uuid)) S.incoming.unshift({ ...m.user, ts: Date.now() });
        loadSkins();
        render();
        toast(`${m.user.name} wants to be friends`, "Open Friends to accept.", false, { label: "View", run: openPage });
        break;
      case "accepted":
        toast(`${m.user.name} accepted your friend request`, "", false, { label: "Chat", run: () => openChat(m.user.uuid) });
        break;
      case "invite":
        toast(`${m.from.name} invited you to play`, `${m.server}${m.mc ? " · Minecraft " + m.mc : ""}`, false,
          { label: "Join", run: () => joinServer(m.server, m.mc, m.from.name) });
        break;
      case "error": toast(m.message, "", true); break;
      case "info": toast(m.message); break;
    }
    // The open chat counts as read.
    const o = S.open && friend(S.open);
    if (o?.unread && state.view === "friends" && m.t !== "msg") { o.unread = 0; send({ t: "read", with: o.uuid }); renderList(); }
    badge();
  }

  const notifyOk = () => S.me?.mode !== "dnd";
  const chat = (uuid) => (S.chats[uuid] ||= { messages: [], more: true, loaded: false });

  function onMessage(m) {
    const me = S.me?.uuid;
    const peer = m.from === me ? m.to : m.from;
    const c = chat(peer);
    if (m.nonce && S.pending[m.nonce]) {
      const i = c.messages.indexOf(S.pending[m.nonce]);
      delete S.pending[m.nonce];
      if (i >= 0) c.messages.splice(i, 1);
    }
    if (!c.messages.some((x) => x.id === m.id)) c.messages.push({ id: m.id, from: m.from, text: m.text, ts: m.ts });
    const f = friend(peer);
    if (f) f.last = { text: m.text, ts: m.ts, mine: m.from === me };
    const looking = S.open === peer && state.view === "friends" && document.hasFocus();
    if (m.from !== me) {
      if (looking) send({ t: "read", with: peer });
      else {
        if (f) f.unread = (f.unread || 0) + 1;
        if (notifyOk()) toast(f?.name || "Message", m.text.length > 120 ? m.text.slice(0, 120) + "…" : m.text, false, { label: "Reply", run: () => openChat(peer) });
      }
    }
    if (S.open === peer) renderMessages("bottom");
    renderList();
  }

  // ------------------------------------------------------------ rendering

  function render() {
    renderMe();
    renderList();
    renderChat();
    badge();
  }

  function renderMe() {
    const box = $("fr-me");
    const st = S.status;
    if (st.state !== "online" || !S.me) {
      const msg = st.state === "unavailable" ? st.message : st.state === "offline" ? st.message || "Offline" : "Connecting to Mikraze…";
      box.innerHTML = `<div class="fr-me-row"><span class="fr-conn ${st.state}"></span><div><b>Friends</b><small>${esc(msg)}</small></div></div>`;
      return;
    }
    if (S.editingStatus) return; // don't redraw under the cursor
    const me = S.me;
    box.innerHTML = `
      <div class="fr-me-row">
        <span class="fr-head-wrap">${head(key(me.uuid), "fr-head")}<i class="fr-dot ${me.mode === "invisible" ? "off" : me.mode === "dnd" ? "dnd" : me.mode === "away" ? "away" : "on"}"></i></span>
        <div class="fr-me-text">
          <b>${esc(me.name)}</b>
          <select id="fr-mode" title="Your status">${Object.entries(MODES).map(([k, v]) => `<option value="${k}" ${me.mode === k ? "selected" : ""}>${v}</option>`).join("")}</select>
        </div>
      </div>
      <input id="fr-status" maxlength="60" placeholder="Set a status… (e.g. recording, AFK)" value="${esc(me.status || "")}" />
      <label class="toggle-line small"><span class="switch"><input type="checkbox" id="fr-share" ${me.share ? "checked" : ""}/><span></span></span> Show friends which server I'm on</label>`;
    paintHeads(box);
    const save = () => send({ t: "status", mode: $("fr-mode").value, text: $("fr-status").value, share: $("fr-share").checked });
    $("fr-mode").onchange = save;
    $("fr-share").onchange = save;
    $("fr-status").onfocus = () => (S.editingStatus = true);
    $("fr-status").onblur = () => { S.editingStatus = false; if ($("fr-status").value !== (me.status || "")) save(); };
    $("fr-status").onkeydown = (e) => { if (e.key === "Enter") e.target.blur(); };
  }

  function row(f) {
    const active = S.open === f.uuid ? "active" : "";
    const sub = f.status ? `<span class="fr-status-text">“${esc(f.status)}”</span>` : "";
    return `<button class="fr-row ${active} ${f.online ? "" : "off"}" data-chat="${f.uuid}">
      <span class="fr-head-wrap">${head(key(f.uuid), "fr-head")}<i class="fr-dot ${dot(f)}"></i></span>
      <span class="fr-row-text"><b>${esc(f.name)}</b><small class="${inGame(f) ? "ingame" : ""}">${esc(activityText(f))}</small>${sub}</span>
      ${f.unread ? `<span class="count hot">${f.unread}</span>` : ""}
    </button>`;
  }

  function renderList() {
    const list = $("fr-list");
    if (S.status.state !== "online") { list.innerHTML = ""; return; }
    const rank = (f) => (!f.online ? 3 : inGame(f) ? 0 : f.mode === "away" ? 2 : 1);
    const sorted = [...S.friends].sort((a, b) => rank(a) - rank(b) || (b.last?.ts || 0) - (a.last?.ts || 0) || a.name.localeCompare(b.name));
    const groups = [
      ["Playing", sorted.filter((f) => rank(f) === 0)],
      ["Online", sorted.filter((f) => rank(f) === 1 || rank(f) === 2)],
      ["Offline", sorted.filter((f) => rank(f) === 3)],
    ];
    let html = "";
    if (S.incoming.length) {
      html += `<div class="fr-group">Friend requests <span class="count hot">${S.incoming.length}</span></div>`;
      html += S.incoming.map((r) => `<div class="fr-req">
          <span class="fr-head-wrap">${head(key(r.uuid), "fr-head")}</span>
          <span class="fr-row-text"><b>${esc(r.name)}</b><small>wants to be friends</small></span>
          <button class="btn small hot" data-accept="${r.uuid}">Accept</button>
          <button class="btn small ghost" data-decline="${r.uuid}" title="Decline">✕</button>
        </div>`).join("");
    }
    for (const [title, fs] of groups) {
      if (!fs.length) continue;
      html += `<div class="fr-group">${title} <span class="count">${fs.length}</span></div>` + fs.map(row).join("");
    }
    if (S.outgoing.length) {
      html += `<div class="fr-group">Sent requests</div>` + S.outgoing.map((r) => `<div class="fr-req sent">
          <span class="fr-row-text"><b>${esc(r.name)}</b><small>waiting for them to accept</small></span>
          <button class="btn small ghost" data-cancel="${r.uuid}">Cancel</button></div>`).join("");
    }
    if (!S.friends.length && !S.incoming.length && !S.outgoing.length) {
      html += `<div class="fr-empty"><div class="fr-empty-ico">👋</div><b>No friends yet</b><p>Type a friend's Minecraft name above. They need Mikraze too.</p></div>`;
    }
    if (S.blocked.length) {
      html += `<details class="fr-blocked"><summary>Blocked (${S.blocked.length})</summary>${S.blocked.map((b) => `<div class="fr-req sent"><span class="fr-row-text"><b>${esc(b.name)}</b></span><button class="btn small ghost" data-unblock="${b.uuid}">Unblock</button></div>`).join("")}</details>`;
    }
    list.innerHTML = html;
    paintHeads(list);
    list.querySelectorAll("[data-chat]").forEach((b) => (b.onclick = () => openChat(b.dataset.chat)));
    list.querySelectorAll("[data-accept]").forEach((b) => (b.onclick = () => send({ t: "accept", uuid: b.dataset.accept })));
    list.querySelectorAll("[data-decline]").forEach((b) => (b.onclick = () => send({ t: "decline", uuid: b.dataset.decline })));
    list.querySelectorAll("[data-cancel]").forEach((b) => (b.onclick = () => send({ t: "cancel", uuid: b.dataset.cancel })));
    list.querySelectorAll("[data-unblock]").forEach((b) => (b.onclick = () => send({ t: "unblock", uuid: b.dataset.unblock })));
  }

  function renderChat() {
    const box = $("fr-chat");
    const f = S.open && friend(S.open);
    if (!f) {
      const online = S.friends.filter((x) => x.online).length;
      box.innerHTML = `<div class="fr-chat-empty">
        <div class="fr-big-ico">💬</div>
        <h2 class="hot-text">FRIENDS</h2>
        <p>${S.status.state === "online" ? (S.friends.length ? `${online} of ${S.friends.length} friends online. Pick one to chat, see where they play and join them.` : "Add friends by their Minecraft name. You can chat, see which server they're on and join them with one click.") : esc(S.status.message || "Connecting…")}</p>
        <p class="hint">In game, press <b>O</b> for the same Friends menu.</p></div>`;
      return;
    }
    box.innerHTML = `
      <div class="fr-chat-head" id="fr-chat-head"></div>
      <div class="fr-msgs" id="fr-msgs"></div>
      <form class="fr-compose" id="fr-compose" autocomplete="off">
        <input id="fr-text" maxlength="500" placeholder="Message ${esc(f.name)}…" />
        <button class="btn hot" type="submit">Send</button>
      </form>`;
    renderChatHead();
    renderMessages("bottom");
    $("fr-compose").onsubmit = (e) => { e.preventDefault(); sendMessage(); };
    $("fr-msgs").onscroll = () => {
      const c = chat(f.uuid);
      if ($("fr-msgs").scrollTop < 40 && c.more && c.loaded && !c.loadingOlder) {
        c.loadingOlder = true;
        send({ t: "history", with: f.uuid, before: c.messages[0]?.id });
        setTimeout(() => (c.loadingOlder = false), 800);
      }
    };
    setTimeout(() => $("fr-text")?.focus(), 30);
  }

  function renderChatHead() {
    const el = $("fr-chat-head");
    const f = S.open && friend(S.open);
    if (!el || !f) return;
    const canJoin = f.online && f.activity?.kind === "server" && !f.activity.hidden;
    const canInvite = S.me?.activity?.kind === "server" && f.online;
    el.innerHTML = `
      <span class="fr-head-wrap big">${head(key(f.uuid), "fr-head")}<i class="fr-dot ${dot(f)}"></i></span>
      <div class="fr-chat-title">
        <b>${esc(f.name)}</b>
        <small class="${inGame(f) ? "ingame" : ""}">${esc(activityText(f))}${f.activity?.mc && f.online ? ` · ${esc(f.activity.mc)}` : ""}${f.mode === "dnd" && f.online ? " · Do not disturb" : f.mode === "away" && f.online ? " · Away" : ""}</small>
        ${f.status ? `<span class="fr-status-text">“${esc(f.status)}”</span>` : ""}
      </div>
      <div class="fr-actions">
        ${canJoin ? `<button class="btn hot" id="fr-join" title="Start Minecraft and join ${esc(f.activity.server)}">▶ Join</button>` : ""}
        ${canInvite ? `<button class="btn" id="fr-invite" title="Ask ${esc(f.name)} to join you on ${esc(S.me.activity.server)}">✉ Invite</button>` : ""}
        <div class="fr-more-wrap">
          <button class="btn ghost" id="fr-more" title="More">⋯</button>
          <div class="menu hidden" id="fr-more-menu">
            <button data-act="remove">Remove friend</button>
            <button data-act="block" class="danger">Block ${esc(f.name)}</button>
          </div>
        </div>
      </div>`;
    paintHeads(el);
    if (canJoin) $("fr-join").onclick = () => join(f.uuid);
    if (canInvite) $("fr-invite").onclick = () => send({ t: "invite", to: f.uuid });
    $("fr-more").onclick = (e) => { e.stopPropagation(); $("fr-more-menu").classList.toggle("hidden"); };
    $("fr-more-menu").querySelectorAll("button").forEach((b) => (b.onclick = () => {
      $("fr-more-menu").classList.add("hidden");
      const what = b.dataset.act;
      const sure = what === "block"
        ? confirm(`Block ${f.name}? They stop being your friend and can't send you requests. They aren't told.`)
        : confirm(`Remove ${f.name} from your friends? Your chat history stays on the server for them.`);
      if (sure) { send({ t: what, uuid: f.uuid }); S.open = null; renderChat(); }
    }));
  }

  function renderMessages(scroll) {
    const box = $("fr-msgs");
    const f = S.open && friend(S.open);
    if (!box || !f) return;
    const c = chat(f.uuid);
    const prevH = box.scrollHeight, prevTop = box.scrollTop;
    const me = S.me?.uuid;
    let html = c.more && c.loaded ? `<div class="fr-older">Scroll up for older messages</div>` : "";
    if (!c.loaded) html = `<div class="fr-older">Loading…</div>`;
    let lastDay = "", lastFrom = "", lastTs = 0;
    for (const m of c.messages) {
      const d = new Date(m.ts);
      const day = d.toDateString();
      if (day !== lastDay) {
        const today = new Date().toDateString(), yest = new Date(Date.now() - 864e5).toDateString();
        html += `<div class="fr-day"><span>${day === today ? "Today" : day === yest ? "Yesterday" : d.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" })}</span></div>`;
        lastDay = day; lastFrom = "";
      }
      const mine = m.from === me;
      const grouped = lastFrom === m.from && m.ts - lastTs < 5 * 60e3;
      html += `<div class="fr-msg ${mine ? "mine" : ""} ${grouped ? "grouped" : ""} ${m.pending ? "pending" : ""}">
        <div class="fr-bubble">${linkify(esc(m.text))}</div>
        ${grouped ? "" : `<time>${d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}</time>`}
      </div>`;
      lastFrom = m.from; lastTs = m.ts;
    }
    if (c.loaded && !c.messages.length) html += `<div class="fr-first">Say hi to ${esc(f.name)} 👋</div>`;
    box.innerHTML = html;
    if (scroll === "bottom") box.scrollTop = box.scrollHeight;
    else box.scrollTop = prevTop + (box.scrollHeight - prevH);
  }

  // Server addresses and web links become clickable; nothing else is HTML.
  function linkify(html) {
    return html.replace(/\bhttps?:\/\/[^\s<]+/g, (u) => `<a href="#" data-url="${u}">${u}</a>`);
  }

  // ------------------------------------------------------------ actions

  function openPage() {
    state.view = "friends";
    renderSidebar();
    render();
  }

  function openChat(uuid) {
    if (state.view !== "friends") { state.view = "friends"; renderSidebar(); }
    S.open = uuid;
    const c = chat(uuid);
    if (!c.loaded) send({ t: "history", with: uuid });
    const f = friend(uuid);
    if (f?.unread) { f.unread = 0; send({ t: "read", with: uuid }); }
    render();
  }

  function sendMessage() {
    const input = $("fr-text");
    const text = input.value.trim();
    if (!text || !S.open) return;
    const nonce = Math.random().toString(36).slice(2, 12);
    const msg = { id: "p" + nonce, from: S.me?.uuid, text, ts: Date.now(), pending: true };
    S.pending[nonce] = msg;
    chat(S.open).messages.push(msg);
    input.value = "";
    renderMessages("bottom");
    send({ t: "msg", to: S.open, text, nonce }).then((ok) => {
      if (!ok) { msg.failed = true; toast("Not sent", "You're not connected to Mikraze right now.", true); }
    });
  }

  function join(uuid) {
    const f = friend(uuid);
    if (!f || f.activity?.kind !== "server" || f.activity.hidden) return toast(`${f?.name || "They"} isn't on a server right now`, "", true);
    joinServer(f.activity.server, f.activity.mc, f.name);
  }

  /** Start Minecraft straight into a server, with the profile that matches their version. */
  async function joinServer(server, mc, who) {
    if (state.running.size) {
      return toast("Minecraft is already running", "Join from the game instead: press O for Friends, or use the server list.", true);
    }
    const cur = profile();
    const match = (p) => mc && p.mc_version === mc;
    const pick = (cur && match(cur) && cur) || state.profiles.find(match) || cur;
    if (!pick) return toast("Make a profile first", "", true);
    if (mc && pick.mc_version !== mc) toast(`${who || "They"} play Minecraft ${mc}`, `Starting ${pick.name} (${pick.mc_version}). If it won't connect, make a ${mc} profile.`);
    state.current = pick.id;
    state.view = "profile";
    renderSidebar();
    renderProfile();
    toast(`Joining ${server}`, `Starting ${pick.name}…`);
    await launch(server, pick);
  }

  // What the launcher itself is doing: a game it started (only matters for versions without the
  // Mikraze HUD, which reports its own server; the server prefers the game's report).
  let reported = null;
  function reportActivity(force = false) {
    const p = S.playing;
    const a = p ? { kind: "playing", mc: p.mc, profile: p.name } : { kind: "launcher" };
    const k = JSON.stringify(a);
    if (!force && k === reported) return;
    reported = k;
    send({ t: "activity", activity: a });
  }

  function gameState(profileId, running) {
    const p = state.profiles.find((x) => x.id === profileId);
    S.playing = running && p ? { id: p.id, mc: p.mc_version, name: p.name } : null;
    reportActivity();
  }

  function accountMaybeChanged() {
    const acc = typeof currentAccount === "function" ? currentAccount() : null;
    const k = acc?.key || null;
    if (S.lastAccount !== null && k !== S.lastAccount) {
      S.chats = {};
      S.open = null;
      call("social_reconnect", {}, { quiet: true });
    }
    S.lastAccount = k;
  }

  // ------------------------------------------------------------ start

  function init() {
    $("friends-btn").onclick = openPage;
    $("fr-add").onsubmit = (e) => {
      e.preventDefault();
      const name = $("fr-add-name").value.trim();
      if (!/^[A-Za-z0-9_]{1,16}$/.test(name)) return toast("That isn't a Minecraft name", "Letters, numbers and _ only, up to 16.", true);
      send({ t: "add", name });
      $("fr-add-name").value = "";
    };
    document.addEventListener("click", (e) => {
      const a = e.target.closest?.("#fr-msgs a[data-url]");
      if (a) { e.preventDefault(); call("open_url", { url: a.dataset.url }, { quiet: true }).catch(() => {}); }
      if (!e.target.closest?.(".fr-more-wrap")) $("fr-more-menu")?.classList.add("hidden");
    });
    window.addEventListener("focus", () => {
      if (state.view === "friends" && S.open && friend(S.open)?.unread) openChat(S.open);
    });
    listen("social", (e) => onEvent(e.payload));
    listen("social-status", (e) => {
      const was = S.status.state;
      S.status = e.payload;
      if (S.status.state === "offline" || S.status.state === "unavailable") S.me = null;
      if (was !== S.status.state) { reported = null; render(); }
    });
    // Only fills in the status if no event got here first.
    call("social_status", {}, { quiet: true }).then((s) => { if (s && S.status.state === "connecting" && !S.me) { S.status = s; render(); } }).catch(() => {});
    // Follow account switches.
    const orig = window.renderAccount;
    if (typeof orig === "function") {
      window.renderAccount = function (...args) { const r = orig.apply(this, args); accountMaybeChanged(); return r; };
    }
    accountMaybeChanged();
    // Keep "last seen 5 min ago" fresh.
    setInterval(() => { if (state.view === "friends") { renderList(); renderChatHead(); } }, 60_000);
    render();
  }

  return { init, gameState, openPage, openChat };
})();

window.Friends = Friends;
Friends.init();
