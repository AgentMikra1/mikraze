package dev.mikraze.hud;

import com.google.gson.Gson;
import com.google.gson.JsonObject;
import java.io.File;
import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import net.fabricmc.fabric.api.client.screen.v1.ScreenEvents;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.toasts.SystemToast;
import net.minecraft.client.gui.screens.GenericMessageScreen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.network.chat.Component;

/**
 * Opens a replay straight into the Flashback / ReplayMod editor when the launcher asked for it.
 * The launcher writes "mikraze-open-replay.json" into the game folder before starting the game;
 * on the first title screen we read it, delete it and hand the file to the replay mod.
 * Both mods are called through their public methods by name, so neither is needed to build this.
 */
public final class ReplayOpener {
	private ReplayOpener() {}
	public static final String REQUEST_FILE = "mikraze-open-replay.json";
	private static boolean checked;

	public static void register() {
		ScreenEvents.AFTER_INIT.register((client, screen, w, h) -> {
			if (checked || !(screen instanceof TitleScreen || screen instanceof dev.mikraze.hud.gui.MikrazeTitleScreen)) return;
			checked = true;
			Path request = FabricLoader.getInstance().getGameDir().resolve(REQUEST_FILE);
			if (!Files.exists(request)) return;
			String kind, file;
			try {
				JsonObject o = new Gson().fromJson(Files.readString(request), JsonObject.class);
				kind = o.get("kind").getAsString();
				file = o.get("path").getAsString();
			} catch (Exception e) {
				fail(client, "Couldn't read the replay request: " + e.getMessage());
				return;
			} finally {
				try { Files.deleteIfExists(request); } catch (Exception ignored) {}
			}
			Path path = Path.of(file);
			if (!Files.exists(path)) { fail(client, "Replay file not found: " + path.getFileName()); return; }
			// Run on the next frame so the title screen has finished setting up.
			client.execute(() -> open(client, kind, path));
		});
	}

	private static void open(Minecraft mc, String kind, Path path) {
		try {
			if (kind.equals("flashback")) {
				if (!FabricLoader.getInstance().isModLoaded("flashback")) { fail(mc, "Flashback isn't installed in this profile."); return; }
				mc.setScreenAndShow(new GenericMessageScreen(Component.literal("Opening " + path.getFileName() + " in Flashback…")));
				Class.forName("com.moulberry.flashback.Flashback").getMethod("openReplayWorld", Path.class).invoke(null, path);
			} else {
				if (!FabricLoader.getInstance().isModLoaded("replaymod")) { fail(mc, "ReplayMod isn't installed in this profile."); return; }
				Class<?> cls = Class.forName("com.replaymod.replay.ReplayModReplay");
				Field instance = cls.getField("instance");
				cls.getMethod("startReplay", File.class).invoke(instance.get(null), path.toFile());
			}
		} catch (Throwable t) {
			Throwable cause = t.getCause() != null ? t.getCause() : t;
			System.err.println("[Mikraze] Couldn't open replay " + path + ": " + cause);
			mc.setScreen(new TitleScreen());
			fail(mc, "Couldn't open the replay: " + cause.getClass().getSimpleName());
		}
	}

	private static void fail(Minecraft mc, String message) {
		System.err.println("[Mikraze] " + message);
		SystemToast.add(mc.getToastManager(), SystemToast.SystemToastId.PACK_LOAD_FAILURE, Component.literal("Mikraze"), Component.literal(message));
	}
}
