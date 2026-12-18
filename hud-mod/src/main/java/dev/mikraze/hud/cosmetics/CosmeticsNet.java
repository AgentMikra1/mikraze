package dev.mikraze.hud.cosmetics;

import com.google.gson.Gson;
import com.google.gson.JsonObject;
import java.net.URI;
import java.net.URLEncoder;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.net.http.WebSocket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.time.Duration;
import java.util.EnumMap;
import java.util.HexFormat;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.CompletionStage;
import java.util.concurrent.ConcurrentHashMap;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.fabricmc.fabric.api.client.networking.v1.ClientPlayConnectionEvents;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ServerData;

/**
 * Talks to the Mikraze server: downloads what every Mikraze player wears, uploads your outfit,
 * and keeps a live connection per Minecraft server so emotes show up for the others right away.
 * The launcher writes config/mikraze-account.json (server + token) before each launch.
 */
public final class CosmeticsNet {
	private CosmeticsNet() {}
	private static final String DEFAULT_SERVER = "https://mikraze-codes.agentmikra2000.workers.dev";
	private static final Gson GSON = new Gson();
	private static final HttpClient HTTP = HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(8)).build();

	private static final Map<UUID, Map<Slot, String>> OTHERS = new ConcurrentHashMap<>();
	/** Same, by lower-case name: offline-mode servers give players other UUIDs than their accounts. */
	private static final Map<String, Map<Slot, String>> BY_NAME = new ConcurrentHashMap<>();
	private static String server = DEFAULT_SERVER, token;
	private static boolean fromLauncher;
	private static volatile long nextFetch, lastFetchOk;
	private static volatile String status = "Connecting…";
	private static volatile boolean saving, announced;

	// live room
	private static volatile WebSocket socket;
	private static volatile String room;
	private static volatile long reconnectAt;
	private static int failures;

	public static void register() {
		readAccount();
		ClientTickEvents.END_CLIENT_TICK.register(mc -> tick(mc));
		ClientPlayConnectionEvents.JOIN.register((h, s, mc) -> { nextFetch = 0; mc.execute(() -> joinRoom(mc)); });
		ClientPlayConnectionEvents.DISCONNECT.register((h, mc) -> leaveRoom());
	}

	private static void readAccount() {
		try {
			Path p = FabricLoader.getInstance().getConfigDir().resolve("mikraze-account.json");
			if (!Files.exists(p)) return;
			fromLauncher = true;
			JsonObject o = GSON.fromJson(Files.readString(p), JsonObject.class);
			if (o.has("server") && o.get("server").getAsString().startsWith("http")) server = o.get("server").getAsString().replaceAll("/+$", "");
			if (o.has("token")) token = o.get("token").getAsString();
		} catch (Exception e) {
			System.err.println("[Mikraze] Couldn't read mikraze-account.json: " + e);
		}
	}

	public static String server() { return server; }
	public static String token() { return token; }

	/** Whether your outfit can be shared (the launcher gave us a token). */
	public static boolean canShare() { return token != null && !token.isEmpty(); }

	public static String status() {
		if (!canShare()) return fromLauncher
			? "Only you can see your cosmetics right now: the launcher couldn't get a Mikraze login for sharing"
			: "Only you can see your cosmetics: start the game from the Mikraze launcher to share them";
		return status;
	}

	public static int playersOnline() { return OTHERS.size(); }

	static Map<Slot, String> others(UUID id) { return OTHERS.get(id); }
	static Map<Slot, String> byName(String name) { return name == null ? null : BY_NAME.get(name.toLowerCase(java.util.Locale.ROOT)); }

	private static void tick(Minecraft mc) {
		long now = System.currentTimeMillis();
		if (now >= nextFetch) { nextFetch = now + 120_000; fetchAll(); }
		if (socket == null && room != null && now >= reconnectAt) connect(room);
	}

	/** Re-download the list soon (someone changed their outfit). */
	static void refreshSoon() { nextFetch = Math.min(nextFetch, System.currentTimeMillis() + 3000); }

	private static void fetchAll() {
		HttpRequest req = HttpRequest.newBuilder(URI.create(server + "/cos/all")).timeout(Duration.ofSeconds(15)).GET().build();
		HTTP.sendAsync(req, HttpResponse.BodyHandlers.ofString()).whenComplete((resp, err) -> {
			if (err != null || resp.statusCode() != 200) {
				if (lastFetchOk == 0) status = "Couldn't reach the Mikraze server, trying again soon";
				nextFetch = System.currentTimeMillis() + 30_000;
				return;
			}
			try {
				JsonObject users = GSON.fromJson(resp.body(), JsonObject.class).getAsJsonObject("users");
				Map<UUID, Map<Slot, String>> fresh = new ConcurrentHashMap<>();
				Map<String, Map<Slot, String>> names = new ConcurrentHashMap<>();
				Map<UUID, String[]> skins = new java.util.HashMap<>();
				for (var e : users.entrySet()) {
					UUID id = parseUuid(e.getKey());
					if (id == null) continue;
					Map<Slot, String> wear = new EnumMap<>(Slot.class);
					JsonObject c = e.getValue().getAsJsonObject().getAsJsonObject("c");
					if (c != null) for (var ce : c.entrySet()) {
						Slot s = Slot.byKey(ce.getKey());
						if (s != null && Catalog.get(s, ce.getValue().getAsString()) != null) wear.put(s, ce.getValue().getAsString());
					}
					fresh.put(id, wear);
					JsonObject u = e.getValue().getAsJsonObject();
					if (u.has("s")) skins.put(id, new String[] {u.get("s").getAsString(), u.has("sv") ? u.get("sv").getAsString() : "classic"});
					var n = e.getValue().getAsJsonObject().get("n");
					if (n != null && !n.getAsString().isEmpty()) names.put(n.getAsString().toLowerCase(java.util.Locale.ROOT), wear);
				}
				MikrazeSkins.update(server, skins);
				OTHERS.keySet().retainAll(fresh.keySet());
				OTHERS.putAll(fresh);
				BY_NAME.keySet().retainAll(names.keySet());
				BY_NAME.putAll(names);
				lastFetchOk = System.currentTimeMillis();
				// Not on the list yet: add yourself, so other Mikraze players see the logo by your name.
				UUID me = Wardrobe.self();
				if (canShare() && me != null && !fresh.containsKey(me) && !announced) {
					announced = true;
					Minecraft.getInstance().execute(CosmeticsNet::save);
				}
				if (!saving) status = "Shared: every Mikraze player can see your cosmetics";
			} catch (Exception ex) {
				System.err.println("[Mikraze] Bad cosmetics list: " + ex);
			}
		});
	}

	/** Upload your outfit. */
	public static void save() {
		Wardrobe.save();
		if (!canShare()) return;
		UUID me = Wardrobe.self();
		if (me == null) return;
		JsonObject body = new JsonObject();
		body.addProperty("token", token);
		body.addProperty("uuid", me.toString());
		body.addProperty("name", Minecraft.getInstance().getUser().getName());
		JsonObject c = new JsonObject();
		Wardrobe.MINE.forEach((s, id) -> c.addProperty(s.key, id));
		body.add("cosmetics", c);
		saving = true;
		status = "Saving…";
		HttpRequest req = HttpRequest.newBuilder(URI.create(server + "/cos/save")).timeout(Duration.ofSeconds(15))
			.header("content-type", "application/json").POST(HttpRequest.BodyPublishers.ofString(GSON.toJson(body))).build();
		HTTP.sendAsync(req, HttpResponse.BodyHandlers.ofString()).whenComplete((resp, err) -> {
			saving = false;
			if (err != null) { status = "Couldn't reach the Mikraze server: your outfit is saved here and will be shared next time"; return; }
			try {
				JsonObject o = GSON.fromJson(resp.body(), JsonObject.class);
				if (o.has("ok") && o.get("ok").getAsBoolean()) {
					status = "Saved: every Mikraze player can see your cosmetics";
					send("{\"t\":\"cos\"}");
				} else {
					status = o.has("message") ? o.get("message").getAsString() : "The Mikraze server said no (" + resp.statusCode() + ")";
				}
			} catch (Exception ex) {
				status = "The Mikraze server sent something odd (" + resp.statusCode() + ")";
			}
		});
	}

	// ------------------------------------------------------------ live emotes

	private static void joinRoom(Minecraft mc) {
		leaveRoom();
		ServerData d = mc.getCurrentServer();
		if (d == null || !canShare()) return; // singleplayer: nobody to tell
		try {
			byte[] h = MessageDigest.getInstance("SHA-256").digest(d.ip.trim().toLowerCase().getBytes(StandardCharsets.UTF_8));
			room = HexFormat.of().formatHex(h, 0, 16);
			failures = 0;
			reconnectAt = 0;
		} catch (Exception ignored) {}
	}

	private static void leaveRoom() {
		room = null;
		WebSocket s = socket;
		socket = null;
		if (s != null) try { s.sendClose(WebSocket.NORMAL_CLOSURE, "bye"); } catch (Exception ignored) {}
	}

	private static void connect(String forRoom) {
		UUID me = Wardrobe.self();
		if (me == null) return;
		reconnectAt = System.currentTimeMillis() + Math.min(300_000, 5_000L << Math.min(6, failures)); // back off
		String ws = server.replaceFirst("^http", "ws") + "/live?room=" + forRoom + "&uuid=" + me.toString().replace("-", "")
			+ "&token=" + URLEncoder.encode(token, StandardCharsets.UTF_8);
		HTTP.newWebSocketBuilder().connectTimeout(Duration.ofSeconds(10)).buildAsync(URI.create(ws), new Listener())
			.whenComplete((s, err) -> {
				if (err != null) { failures++; return; }
				if (!forRoom.equals(room)) { s.sendClose(WebSocket.NORMAL_CLOSURE, "left"); return; }
				socket = s;
				failures = 0;
			});
	}

	static void send(String json) {
		WebSocket s = socket;
		if (s != null) try { s.sendText(json, true); } catch (Exception e) { socket = null; }
	}

	private static final class Listener implements WebSocket.Listener {
		private final StringBuilder buf = new StringBuilder();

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
			if (socket == ws) socket = null;
			return null;
		}

		@Override public void onError(WebSocket ws, Throwable error) {
			if (socket == ws) socket = null;
			failures++;
		}
	}

	private static void handle(String text) {
		try {
			JsonObject m = GSON.fromJson(text, JsonObject.class);
			String t = m.get("t").getAsString();
			UUID who = parseUuid(m.has("u") ? m.get("u").getAsString() : "");
			switch (t) {
				case "emote" -> { if (who != null && m.has("id")) Emotes.play(who, m.get("id").getAsString()); }
				case "stop" -> { if (who != null) Emotes.stop(who); }
				case "cos" -> refreshSoon();
				default -> {}
			}
		} catch (Exception ignored) {}
	}

	static UUID parseUuid(String s) {
		String h = s.replace("-", "");
		if (!h.matches("[0-9a-fA-F]{32}")) return null;
		return UUID.fromString(h.replaceFirst("(.{8})(.{4})(.{4})(.{4})(.{12})", "$1-$2-$3-$4-$5"));
	}
}
