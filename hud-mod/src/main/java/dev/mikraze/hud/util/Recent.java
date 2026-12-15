package dev.mikraze.hud.util;

import com.google.gson.Gson;
import com.google.gson.JsonObject;
import java.nio.file.Files;
import java.nio.file.Path;
import net.fabricmc.fabric.api.client.networking.v1.ClientPlayConnectionEvents;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.world.level.storage.LevelResource;

/** Remembers the last world and server you played, for "Jump back in" on the home screen. */
public final class Recent {
	private Recent() {}
	private static final Gson GSON = new Gson();

	public record World(String id, String name, long time) {}
	public record Server(String name, String ip, long time) {}

	public static World world;
	public static Server server;

	private static Path file() { return FabricLoader.getInstance().getConfigDir().resolve("mikraze-recent.json"); }

	public static void register() {
		load();
		ClientPlayConnectionEvents.JOIN.register((handler, sender, mc) -> mc.execute(() -> remember(mc)));
	}

	private static void remember(Minecraft mc) {
		long now = System.currentTimeMillis();
		try {
			var sp = mc.getSingleplayerServer();
			if (sp != null) {
				Path root = sp.getWorldPath(LevelResource.ROOT).toAbsolutePath().normalize();
				world = new World(root.getFileName().toString(), sp.getWorldData().getLevelName(), now);
			} else {
				ServerData d = mc.getCurrentServer();
				if (d == null || d.isRealm()) return;
				server = new Server(d.name, d.ip, now);
			}
			save();
		} catch (Exception e) {
			System.err.println("[Mikraze] Couldn't remember the last world/server: " + e);
		}
	}

	private static void load() {
		try {
			if (!Files.exists(file())) return;
			JsonObject o = GSON.fromJson(Files.readString(file()), JsonObject.class);
			if (o.has("world")) world = GSON.fromJson(o.get("world"), World.class);
			if (o.has("server")) server = GSON.fromJson(o.get("server"), Server.class);
		} catch (Exception e) {
			System.err.println("[Mikraze] Couldn't read " + file() + ": " + e);
		}
	}

	private static void save() throws Exception {
		JsonObject o = new JsonObject();
		if (world != null) o.add("world", GSON.toJsonTree(world));
		if (server != null) o.add("server", GSON.toJsonTree(server));
		Files.createDirectories(file().getParent());
		Files.writeString(file(), GSON.toJson(o));
	}

	/** "just now", "5 min ago", "3 h ago", "2 days ago". */
	public static String ago(long t) {
		long s = (System.currentTimeMillis() - t) / 1000;
		if (s < 90) return "just now";
		if (s < 3600) return s / 60 + " min ago";
		if (s < 86400) return s / 3600 + " h ago";
		long d = s / 86400;
		return d == 1 ? "yesterday" : d + " days ago";
	}
}
