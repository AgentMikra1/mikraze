package dev.mikraze.hud.social;

import com.google.gson.Gson;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import dev.mikraze.hud.cosmetics.CosmeticsNet;
import dev.mikraze.hud.cosmetics.Wardrobe;
import dev.mikraze.hud.module.Modules;
import java.net.URI;
import java.net.URLEncoder;
import java.net.http.HttpClient;
import java.net.http.WebSocket;
import java.nio.charset.StandardCharsets;
import java.time.Duration;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletionStage;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.fabricmc.fabric.api.client.networking.v1.ClientPlayConnectionEvents;
import net.minecraft.SharedConstants;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ServerData;

/**
 * Mikraze Friends in game: a WebSocket to the Mikraze server (server/social.js), the same one
 * the launcher uses. Tells friends which server you're on, and keeps the friends list and chats
 * for the Friends screen (O).
 */
public final class Social {
	private Social() {}
	private static final Gson GSON = new Gson();
	private static final HttpClient HTTP = HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(10)).build();

	public static final class Activity {
		public String kind = "offline", server, mc;
		public boolean hidden;
	}

	public static final class Friend {
		public String uuid, name, mode = "offline", status = "";
		public boolean online;
		public Activity activity = new Activity();
		public long lastSeen;
		public int unread;
		public String lastText;

		public boolean inGame() { return online && List.of("server", "singleplayer", "menu", "playing").contains(activity.kind); }
		public boolean joinable() { return online && "server".equals(activity.kind) && !activity.hidden && activity.server != null; }

		public String activityText() {
			if (!online) return lastSeen > 0 ? "Last seen " + ago(lastSeen) : "Offline";
			return switch (activity.kind) {
				case "server" -> activity.hidden ? "Playing on a server" : "On " + activity.server;
				case "singleplayer" -> "Playing singleplayer";
				case "menu" -> "In the game menu";
				case "playing" -> "Playing Minecraft" + (activity.mc != null ? " " + activity.mc : "");
				default -> "In the Mikraze launcher";
			};
		}
	}

	public record Message(long id, String from, String text, long ts, boolean pending) {}
	public record Invite(String uuid, String name, String server, String mc, long ts) {}

	// ---- state (main thread only)
	public static String state = "connecting"; // connecting, online, offline, unavailable
	public static String stateMessage = "";
	public static String myUuid, myName, myMode = "online", myStatus = "";
	public static boolean myShare = true;
	public static Activity myActivity = new Activity();
	public static final List<Friend> FRIENDS = new ArrayList<>();
	public static final List<Friend> INCOMING = new ArrayList<>();
	public static final List<Friend> OUTGOING = new ArrayList<>();
	public static final List<Invite> INVITES = new ArrayList<>();
	public static final Map<String, List<Message>> CHATS = new HashMap<>();
	public static final Map<String, Boolean> CHAT_MORE = new HashMap<>();
	/** Bumped on every change, so screens know when to redraw lists. */
	public static int version;
	/** The friend whose chat is open in the Friends screen (counts as read). */
	public static String openChat;

	private static volatile WebSocket socket;
	private static long reconnectAt;
	private static int failures;
	private static boolean connecting;
	private static String lastActivity = "";

	public static void register() {
		ClientTickEvents.END_CLIENT_TICK.register(Social::tick);
		ClientPlayConnectionEvents.JOIN.register((h, s, mc) -> mc.execute(Social::reportActivity));
		ClientPlayConnectionEvents.DISCONNECT.register((h, mc) -> mc.execute(Social::reportActivity));
	}

	private static void tick(Minecraft mc) {
		if (!Modules.FRIENDS.enabled) {
			if (socket != null) close();
			state = "unavailable";
			stateMessage = "Friends are turned off (Mikraze menu → Gameplay → Friends)";
			return;
		}
		if (socket == null && !connecting && System.currentTimeMillis() >= reconnectAt) connect(mc);
		// The "share my server" switch in the Mikraze menu.
		boolean share = Modules.FRIENDS.shareServer.get();
		if (socket != null && "online".equals(state) && share != myShare) { myShare = share; shareChanged(); }
		INVITES.removeIf(i -> System.currentTimeMillis() - i.ts() > 10 * 60_000);
	}

	private static void connect(Minecraft mc) {
		String token = CosmeticsNet.token();
		var me = Wardrobe.self();
		if (token == null || token.isEmpty() || me == null) {
			state = "unavailable";
			stateMessage = "Start the game from the Mikraze launcher to use Friends";
			reconnectAt = System.currentTimeMillis() + 60_000;
			return;
		}
		myUuid = me.toString().replace("-", "");
		myName = mc.getUser().getName();
		connecting = true;
		if (!"online".equals(state)) state = "connecting";
		String url = CosmeticsNet.server().replaceFirst("^http", "ws") + "/social?client=game&uuid=" + myUuid
			+ "&name=" + URLEncoder.encode(myName, StandardCharsets.UTF_8) + "&token=" + URLEncoder.encode(token, StandardCharsets.UTF_8);
		HTTP.newWebSocketBuilder().connectTimeout(Duration.ofSeconds(12)).buildAsync(URI.create(url), new Listener())
			.whenComplete((ws, err) -> mc.execute(() -> {
				connecting = false;
				if (err != null) {
					failures++;
					state = "offline";
					String m = String.valueOf(err.getMessage());
					stateMessage = m.contains("403") ? "This Minecraft account belongs to another Mikraze user"
						: m.contains("501") ? "Friends aren't switched on on the Mikraze server yet" : "Can't reach the Mikraze server, trying again…";
					reconnectAt = System.currentTimeMillis() + Math.min(120_000, 3_000L << Math.min(6, failures));
					return;
				}
				socket = ws;
				failures = 0;
				lastActivity = "";
			}));
	}

	private static void close() {
		WebSocket s = socket;
		socket = null;
		if (s != null) try { s.sendClose(WebSocket.NORMAL_CLOSURE, "bye"); } catch (Exception ignored) {}
	}

	public static boolean send(JsonObject o) {
		WebSocket s = socket;
		if (s == null) return false;
		try {
			s.sendText(GSON.toJson(o), true);
			return true;
		} catch (Exception e) {
			socket = null;
			return false;
		}
	}

	private static JsonObject msg(String t) {
		JsonObject o = new JsonObject();
		o.addProperty("t", t);
		return o;
	}

	// ------------------------------------------------------------ actions

	public static void reportActivity() {
		Minecraft mc = Minecraft.getInstance();
		JsonObject a = new JsonObject();
		String mcv = SharedConstants.getCurrentVersion().name();
		if (mc.level == null) a.addProperty("kind", "menu");
		else if (mc.hasSingleplayerServer()) a.addProperty("kind", "singleplayer");
		else {
			ServerData d = mc.getCurrentServer();
			a.addProperty("kind", "server");
			if (d != null && !d.isRealm()) a.addProperty("server", d.ip);
			else a.addProperty("server", "realms");
		}
		a.addProperty("mc", mcv);
		String key = a.toString();
		if (key.equals(lastActivity) || socket == null) return;
		lastActivity = key;
		JsonObject o = msg("activity");
		o.add("activity", a);
		send(o);
	}

	public static void setStatus(String mode, String text) {
		myMode = mode;
		myStatus = text;
		JsonObject o = msg("status");
		o.addProperty("mode", mode);
		o.addProperty("text", text);
		o.addProperty("share", Modules.FRIENDS.shareServer.get());
		send(o);
	}

	/** The in-game "share my server" switch changed: tell the server. */
	public static void shareChanged() {
		if (socket != null) setStatus(myMode, myStatus);
	}

	public static void add(String name) { JsonObject o = msg("add"); o.addProperty("name", name); send(o); }
	public static void accept(String uuid) { JsonObject o = msg("accept"); o.addProperty("uuid", uuid); send(o); }
	public static void decline(String uuid) { JsonObject o = msg("decline"); o.addProperty("uuid", uuid); send(o); }
	public static void cancel(String uuid) { JsonObject o = msg("cancel"); o.addProperty("uuid", uuid); send(o); }
	public static void remove(String uuid) { JsonObject o = msg("remove"); o.addProperty("uuid", uuid); send(o); }
	public static void block(String uuid) { JsonObject o = msg("block"); o.addProperty("uuid", uuid); send(o); }
	public static void invite(String uuid) { JsonObject o = msg("invite"); o.addProperty("to", uuid); send(o); }

	public static void history(String uuid, long before) {
		JsonObject o = msg("history");
		o.addProperty("with", uuid);
		if (before > 0) o.addProperty("before", before);
		send(o);
	}

	public static void read(String uuid) {
		Friend f = friend(uuid);
		if (f != null) f.unread = 0;
		JsonObject o = msg("read");
		o.addProperty("with", uuid);
		send(o);
		version++;
	}

	public static boolean sendMessage(String to, String text) {
		String nonce = Long.toHexString(System.nanoTime());
		JsonObject o = msg("msg");
		o.addProperty("to", to);
		o.addProperty("text", text);
		o.addProperty("nonce", nonce);
		boolean ok = send(o);
		if (ok) {
			CHATS.computeIfAbsent(to, k -> new ArrayList<>()).add(new Message(-1, myUuid, text, System.currentTimeMillis(), true));
			PENDING.put(nonce, text);
			version++;
		}
		return ok;
	}

	private static final Map<String, String> PENDING = new HashMap<>();

	public static Friend friend(String uuid) {
		for (Friend f : FRIENDS) if (f.uuid.equals(uuid)) return f;
		return null;
	}

	public static int unreadTotal() {
		int n = 0;
		for (Friend f : FRIENDS) n += f.unread;
		return n + INCOMING.size();
	}

	// ------------------------------------------------------------ from the server

	private static final class Listener implements WebSocket.Listener {
		private final StringBuilder buf = new StringBuilder();

		@Override public void onOpen(WebSocket ws) { ws.request(1); }

		@Override public CompletionStage<?> onText(WebSocket ws, CharSequence data, boolean last) {
			buf.append(data);
			if (last) {
				String text = buf.toString();
				buf.setLength(0);
				Minecraft.getInstance().execute(() -> handle(text));
			}
			ws.request(1);
			return null;
		}

		@Override public CompletionStage<?> onClose(WebSocket ws, int code, String reason) {
			Minecraft.getInstance().execute(() -> lost(ws));
			return null;
		}

		@Override public void onError(WebSocket ws, Throwable error) {
			Minecraft.getInstance().execute(() -> lost(ws));
		}
	}

	private static void lost(WebSocket ws) {
		if (socket != ws) return;
		socket = null;
		state = "connecting";
		failures++;
		reconnectAt = System.currentTimeMillis() + Math.min(60_000, 2_000L << Math.min(5, failures));
		version++;
	}

	private static void handle(String text) {
		JsonObject m;
		try { m = GSON.fromJson(text, JsonObject.class); } catch (Exception e) { return; }
		String t = str(m, "t");
		if (t == null) return;
		state = "online";
		stateMessage = "";
		switch (t) {
			case "state" -> {
				readMe(m.getAsJsonObject("me"));
				fill(FRIENDS, m.getAsJsonArray("friends"));
				fill(INCOMING, m.getAsJsonArray("incoming"));
				fill(OUTGOING, m.getAsJsonArray("outgoing"));
				lastActivity = "";
				reportActivity();
				// Keep the server's "share my server" in step with the in-game switch.
				if (myShare != Modules.FRIENDS.shareServer.get()) shareChanged();
			}
			case "me" -> readMe(m.getAsJsonObject("me"));
			case "presence" -> {
				Friend fresh = friendOf(m.getAsJsonObject("user"));
				Friend old = friend(fresh.uuid);
				if (old == null) break;
				fresh.unread = old.unread;
				fresh.lastText = old.lastText;
				FRIENDS.set(FRIENDS.indexOf(old), fresh);
				if (!old.online && fresh.online && Modules.FRIENDS.onlineToasts.get() && popupsOn())
					FriendToast.show(fresh.uuid, fresh.name, fresh.name + " is online", fresh.activityText());
				else if (old.online && fresh.joinable() && (!old.joinable() || !fresh.activity.server.equals(old.activity.server))
					&& Modules.FRIENDS.onlineToasts.get() && popupsOn())
					FriendToast.show(fresh.uuid, fresh.name, fresh.name + " joined a server", fresh.activity.server + "  ·  O to join");
			}
			case "msg" -> {
				String from = str(m, "from"), to = str(m, "to"), body = str(m, "text"), nonce = str(m, "nonce");
				String peer = from.equals(myUuid) ? to : from;
				List<Message> chat = CHATS.computeIfAbsent(peer, k -> new ArrayList<>());
				if (nonce != null && PENDING.remove(nonce) != null) chat.removeIf(x -> x.pending() && x.text().equals(body));
				long id = m.get("id").getAsLong();
				if (chat.stream().noneMatch(x -> x.id() == id)) chat.add(new Message(id, from, body, m.get("ts").getAsLong(), false));
				Friend f = friend(peer);
				if (f != null) f.lastText = body;
				if (!from.equals(myUuid)) {
					Minecraft mc = Minecraft.getInstance();
					boolean looking = peer.equals(openChat) && mc.screen instanceof dev.mikraze.hud.gui.FriendsScreen;
					if (looking) read(peer);
					else {
						if (f != null) f.unread++;
						if (Modules.FRIENDS.messageToasts.get() && popupsOn())
							FriendToast.show(peer, f != null ? f.name : "Friend", f != null ? f.name : "Message", body);
					}
				}
			}
			case "history" -> {
				String peer = str(m, "with");
				List<Message> chat = CHATS.computeIfAbsent(peer, k -> new ArrayList<>());
				List<Message> older = new ArrayList<>();
				for (JsonElement e : m.getAsJsonArray("messages")) {
					JsonObject o = e.getAsJsonObject();
					long id = o.get("id").getAsLong();
					if (chat.stream().noneMatch(x -> x.id() == id)) older.add(new Message(id, str(o, "from"), str(o, "text"), o.get("ts").getAsLong(), false));
				}
				chat.addAll(0, older);
				CHAT_MORE.put(peer, m.has("more") && m.get("more").getAsBoolean());
			}
			case "read" -> { Friend f = friend(str(m, "with")); if (f != null) f.unread = 0; }
			case "request" -> {
				Friend f = friendOf(m.getAsJsonObject("user"));
				INCOMING.removeIf(x -> x.uuid.equals(f.uuid));
				INCOMING.add(0, f);
				if (popupsOn()) FriendToast.show(f.uuid, f.name, f.name + " wants to be friends", "Press O to accept");
			}
			case "accepted" -> {
				Friend f = friendOf(m.getAsJsonObject("user"));
				FriendToast.show(f.uuid, f.name, f.name + " accepted!", "You're friends now");
			}
			case "invite" -> {
				JsonObject from = m.getAsJsonObject("from");
				Invite inv = new Invite(str(from, "uuid"), str(from, "name"), str(m, "server"), str(m, "mc"), System.currentTimeMillis());
				INVITES.removeIf(i -> i.uuid().equals(inv.uuid()));
				INVITES.add(0, inv);
				FriendToast.show(inv.uuid(), inv.name(), inv.name() + " invited you", inv.server() + "  ·  O to join");
			}
			case "error" -> FriendToast.info("Friends", str(m, "message"));
			case "info" -> FriendToast.info("Friends", str(m, "message"));
			default -> {}
		}
		version++;
	}

	private static boolean popupsOn() { return !"dnd".equals(myMode); }

	private static void readMe(JsonObject me) {
		if (me == null) return;
		myUuid = str(me, "uuid");
		myName = str(me, "name");
		myMode = str(me, "mode");
		myStatus = str(me, "status");
		myShare = !me.has("share") || me.get("share").getAsBoolean();
		myActivity = activityOf(me.getAsJsonObject("activity"));
	}

	private static void fill(List<Friend> list, JsonArray arr) {
		list.clear();
		if (arr != null) for (JsonElement e : arr) list.add(friendOf(e.getAsJsonObject()));
	}

	private static Friend friendOf(JsonObject o) {
		Friend f = new Friend();
		f.uuid = str(o, "uuid");
		f.name = str(o, "name");
		f.online = o.has("online") && o.get("online").getAsBoolean();
		f.mode = o.has("mode") ? str(o, "mode") : "offline";
		f.status = o.has("status") ? str(o, "status") : "";
		f.activity = activityOf(o.getAsJsonObject("activity"));
		f.lastSeen = o.has("lastSeen") && !o.get("lastSeen").isJsonNull() ? o.get("lastSeen").getAsLong() : 0;
		f.unread = o.has("unread") ? o.get("unread").getAsInt() : 0;
		if (o.has("last") && o.get("last").isJsonObject()) f.lastText = str(o.getAsJsonObject("last"), "text");
		return f;
	}

	private static Activity activityOf(JsonObject o) {
		Activity a = new Activity();
		if (o == null) return a;
		a.kind = o.has("kind") ? str(o, "kind") : "offline";
		a.server = str(o, "server");
		a.mc = str(o, "mc");
		a.hidden = o.has("hidden") && o.get("hidden").getAsBoolean();
		return a;
	}

	private static String str(JsonObject o, String k) {
		return o != null && o.has(k) && !o.get(k).isJsonNull() ? o.get(k).getAsString() : null;
	}

	public static String ago(long ts) {
		long s = Math.max(0, (System.currentTimeMillis() - ts) / 1000);
		if (s < 60) return "just now";
		if (s < 3600) return s / 60 + " min ago";
		if (s < 86400) return s / 3600 + " h ago";
		long d = s / 86400;
		return d == 1 ? "yesterday" : d + " days ago";
	}
}
