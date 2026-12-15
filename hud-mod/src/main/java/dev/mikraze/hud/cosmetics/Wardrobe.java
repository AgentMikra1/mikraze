package dev.mikraze.hud.cosmetics;

import com.google.gson.Gson;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import dev.mikraze.hud.module.Modules;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.EnumMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;

/** What you wear (saved in config/mikraze-cosmetics.json) and what other Mikraze players wear. */
public final class Wardrobe {
	private Wardrobe() {}
	private static final Gson GSON = new Gson();

	/** Your outfit. Everyone gets the Mikraze badge to start with. */
	public static final Map<Slot, String> MINE = new EnumMap<>(Slot.class);
	/** The emotes on your emote wheel (up to 8). */
	public static final List<String> WHEEL = new ArrayList<>(List.of("wave", "dance", "clap", "dab", "cheer", "floss", "heart", "sit"));

	static { MINE.put(Slot.BADGE, "mikraze"); }

	private static Path file() { return FabricLoader.getInstance().getConfigDir().resolve("mikraze-cosmetics.json"); }

	public static void load() {
		try {
			if (!Files.exists(file())) return;
			JsonObject o = GSON.fromJson(Files.readString(file()), JsonObject.class);
			if (o.has("wear")) {
				MINE.clear();
				for (var e : o.getAsJsonObject("wear").entrySet()) {
					Slot s = Slot.byKey(e.getKey());
					if (s != null && Catalog.get(s, e.getValue().getAsString()) != null) MINE.put(s, e.getValue().getAsString());
				}
			}
			if (o.has("wheel")) {
				WHEEL.clear();
				for (var e : o.getAsJsonArray("wheel")) if (Emotes.get(e.getAsString()) != null && WHEEL.size() < 8) WHEEL.add(e.getAsString());
			}
		} catch (Exception e) {
			System.err.println("[Mikraze] Couldn't read cosmetics: " + e);
		}
	}

	public static void save() {
		JsonObject o = new JsonObject();
		JsonObject wear = new JsonObject();
		MINE.forEach((s, id) -> wear.addProperty(s.key, id));
		o.add("wear", wear);
		JsonArray wheel = new JsonArray();
		WHEEL.forEach(wheel::add);
		o.add("wheel", wheel);
		try {
			Files.writeString(file(), GSON.toJson(o));
		} catch (Exception e) {
			System.err.println("[Mikraze] Couldn't save cosmetics: " + e);
		}
	}

	public static UUID self() {
		var u = Minecraft.getInstance().getUser();
		return u == null ? null : u.getProfileId();
	}

	/** What this player wears, or null when they aren't a Mikraze player (or cosmetics are off). */
	public static Map<Slot, String> of(UUID id) {
		if (id == null || !Modules.COSMETICS.enabled) return null;
		if (id.equals(self())) return Modules.COSMETICS.showOwn.get() ? MINE : null;
		var mc = Minecraft.getInstance();
		var p = mc.level == null ? null : mc.level.getPlayerByUUID(id);
		String name = p == null ? null : p.getGameProfile().name();
		// Offline-mode servers: your own player has another UUID than your account.
		if (name != null && mc.getUser() != null && name.equalsIgnoreCase(mc.getUser().getName()) && p == mc.player)
			return Modules.COSMETICS.showOwn.get() ? MINE : null;
		if (!Modules.COSMETICS.showOthers.get()) return null;
		Map<Slot, String> m = CosmeticsNet.others(id);
		return m != null ? m : CosmeticsNet.byName(name);
	}

	public static Catalog.Item item(UUID id, Slot s) {
		Map<Slot, String> m = of(id);
		return m == null ? null : Catalog.get(s, m.get(s));
	}

	/** Whether this player plays with Mikraze (by account UUID, or by name on offline-mode servers). */
	public static boolean isMikraze(UUID id, String name) {
		if (id != null && (id.equals(self()) || CosmeticsNet.others(id) != null)) return true;
		var u = Minecraft.getInstance().getUser();
		if (name != null && u != null && name.equalsIgnoreCase(u.getName())) return true;
		return CosmeticsNet.byName(name) != null;
	}
}
