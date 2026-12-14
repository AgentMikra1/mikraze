package dev.mikraze.hud.util;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonObject;
import dev.mikraze.hud.module.HudModule;
import dev.mikraze.hud.module.Module;
import dev.mikraze.hud.module.Modules;
import dev.mikraze.hud.setting.Setting;
import java.nio.file.Files;
import java.nio.file.Path;
import net.fabricmc.loader.api.FabricLoader;

/** Saves module states, settings and HUD positions to config/mikraze.json. */
public final class Config {
	private Config() {}
	private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();

	private static Path file() { return FabricLoader.getInstance().getConfigDir().resolve("mikraze.json"); }

	public static void load() {
		try {
			Path f = file();
			if (!Files.exists(f)) return;
			JsonObject root = GSON.fromJson(Files.readString(f), JsonObject.class);
			for (Module m : Modules.ALL) {
				if (!root.has(m.id)) continue;
				JsonObject o = root.getAsJsonObject(m.id);
				if (o.has("enabled")) m.enabled = o.get("enabled").getAsBoolean();
				m.anim = m.enabled ? 1f : 0f;
				if (m instanceof HudModule h) {
					if (o.has("x")) h.x = clamp(o.get("x").getAsDouble(), 0, 1);
					if (o.has("y")) h.y = clamp(o.get("y").getAsDouble(), 0, 1);
					if (o.has("scale")) h.scale = clamp(o.get("scale").getAsDouble(), 0.5, 2.5);
				}
				if (o.has("settings")) {
					JsonObject s = o.getAsJsonObject("settings");
					for (Setting<?> st : m.settings) st.load(s.get(st.id));
				}
			}
		} catch (Exception e) {
			System.err.println("[Mikraze] Couldn't read config, using defaults: " + e);
		}
	}

	public static void save() {
		JsonObject root = new JsonObject();
		for (Module m : Modules.ALL) {
			JsonObject o = new JsonObject();
			o.addProperty("enabled", m.enabled);
			if (m instanceof HudModule h) {
				o.addProperty("x", h.x);
				o.addProperty("y", h.y);
				o.addProperty("scale", h.scale);
			}
			JsonObject s = new JsonObject();
			for (Setting<?> st : m.settings) s.add(st.id, st.save());
			o.add("settings", s);
			root.add(m.id, o);
		}
		try {
			Files.createDirectories(file().getParent());
			Files.writeString(file(), GSON.toJson(root));
		} catch (Exception e) {
			System.err.println("[Mikraze] Couldn't save config: " + e);
		}
	}

	private static double clamp(double v, double lo, double hi) { return Math.max(lo, Math.min(hi, v)); }
}
