package dev.mikraze.hud.cosmetics;

import com.mojang.blaze3d.platform.NativeImage;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.time.Duration;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.core.ClientAsset;
import net.minecraft.resources.Identifier;
import net.minecraft.world.entity.player.PlayerModelType;
import net.minecraft.world.entity.player.PlayerSkin;

/**
 * Mikraze skins: skins that offline accounts set in the launcher, shown to every Mikraze player.
 * Only offline (version 3) UUIDs, so a real player's own skin is never covered up.
 */
public final class MikrazeSkins {
	private MikrazeSkins() {}

	private record Wanted(String hash, boolean slim) {}
	private record Loaded(String hash, Identifier id, boolean slim) {}

	private static final HttpClient HTTP = HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(8)).build();
	private static final Map<UUID, Wanted> WANTED = new ConcurrentHashMap<>();
	private static final Map<UUID, Loaded> LOADED = new ConcurrentHashMap<>();
	private static final Set<String> LOADING = ConcurrentHashMap.newKeySet();
	private static final Map<String, Long> FAILED = new ConcurrentHashMap<>();
	private static String server = "";

	static boolean offline(UUID id) { return id != null && id.version() == 3; }

	/** From the cosmetics list: who has a Mikraze skin now. Runs off the main thread. */
	static void update(String base, Map<UUID, String[]> skins) {
		server = base;
		Map<UUID, Wanted> fresh = new ConcurrentHashMap<>();
		skins.forEach((id, s) -> { if (offline(id) && s[0].matches("[0-9a-f]{16}")) fresh.put(id, new Wanted(s[0], "slim".equals(s[1]))); });
		WANTED.keySet().retainAll(fresh.keySet());
		WANTED.putAll(fresh);
		Minecraft mc = Minecraft.getInstance();
		mc.execute(() -> LOADED.entrySet().removeIf(e -> {
			Wanted w = WANTED.get(e.getKey());
			if (w != null && w.hash().equals(e.getValue().hash())) return false;
			mc.getTextureManager().release(e.getValue().id());
			return true;
		}));
	}

	/** The player's skin with their Mikraze skin on it, or null to keep it. Called on the render thread. */
	public static PlayerSkin apply(UUID id, PlayerSkin base) {
		if (!offline(id) || base == null) return null;
		Wanted w = WANTED.get(id);
		if (w == null) return null;
		Loaded l = LOADED.get(id);
		if (l == null || !l.hash().equals(w.hash())) {
			load(id, w);
			return null;
		}
		ClientAsset.Texture body = new ClientAsset.ResourceTexture(l.id(), l.id());
		return new PlayerSkin(body, base.cape(), base.elytra(), l.slim() ? PlayerModelType.SLIM : PlayerModelType.WIDE, base.secure());
	}

	private static void load(UUID id, Wanted w) {
		String key = id + ":" + w.hash();
		Long failedAt = FAILED.get(key);
		if (failedAt != null && System.currentTimeMillis() - failedAt < 60_000) return;
		if (server.isEmpty() || !LOADING.add(key)) return;
		String uuid = id.toString().replace("-", "");
		HttpRequest req = HttpRequest.newBuilder(URI.create(server + "/skin/" + uuid + "?h=" + w.hash())).timeout(Duration.ofSeconds(15)).GET().build();
		HTTP.sendAsync(req, HttpResponse.BodyHandlers.ofByteArray()).whenComplete((resp, err) -> {
			if (err != null || resp.statusCode() != 200 || resp.body().length > 65536) {
				LOADING.remove(key);
				FAILED.put(key, System.currentTimeMillis());
				return;
			}
			byte[] png = resp.body();
			Minecraft mc = Minecraft.getInstance();
			mc.execute(() -> {
				LOADING.remove(key);
				try {
					NativeImage img = NativeImage.read(png);
					if (img.getWidth() != 64 || img.getHeight() != 64) { img.close(); throw new IllegalArgumentException("not 64x64"); }
					solid(img, 0, 0, 32, 16); // like vanilla: the base layer can't be see-through
					solid(img, 0, 16, 64, 32);
					solid(img, 16, 48, 48, 64);
					Identifier tid = Identifier.fromNamespaceAndPath("mikraze", "skins/" + uuid + "_" + w.hash());
					mc.getTextureManager().register(tid, new DynamicTexture(() -> "Mikraze skin " + uuid, img));
					Loaded old = LOADED.put(id, new Loaded(w.hash(), tid, w.slim()));
					if (old != null && !old.id().equals(tid)) mc.getTextureManager().release(old.id());
				} catch (Exception ex) {
					FAILED.put(key, System.currentTimeMillis());
					System.err.println("[Mikraze] Bad Mikraze skin for " + uuid + ": " + ex);
				}
			});
		});
	}

	private static void solid(NativeImage img, int x0, int y0, int x1, int y1) {
		for (int x = x0; x < x1; x++) for (int y = y0; y < y1; y++) img.setPixel(x, y, img.getPixel(x, y) | 0xFF000000);
	}
}
