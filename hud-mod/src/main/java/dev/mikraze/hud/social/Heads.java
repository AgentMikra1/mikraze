package dev.mikraze.hud.social;

import com.mojang.authlib.GameProfile;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Supplier;
import net.minecraft.client.Minecraft;
import net.minecraft.client.resources.DefaultPlayerSkin;
import net.minecraft.world.entity.player.PlayerSkin;

/** Friends' skins for heads in the Friends screen and pop-ups (looked up once, in the background). */
public final class Heads {
	private Heads() {}
	private static final Map<String, Supplier<PlayerSkin>> SKINS = new ConcurrentHashMap<>();

	public static PlayerSkin skin(String uuidHex, String name) {
		UUID id = uuid(uuidHex);
		if (id == null) return DefaultPlayerSkin.getDefaultSkin();
		Supplier<PlayerSkin> s = SKINS.get(uuidHex);
		if (s != null) return s.get();
		SKINS.put(uuidHex, () -> DefaultPlayerSkin.get(id));
		Minecraft mc = Minecraft.getInstance();
		CompletableFuture.supplyAsync(() -> {
			try {
				var r = mc.services().sessionService().fetchProfile(id, false);
				return r != null ? r.profile() : null;
			} catch (Exception e) {
				return null;
			}
		}).thenAccept(p -> mc.execute(() -> {
			GameProfile profile = p != null ? p : new GameProfile(id, name == null ? "Player" : name);
			SKINS.put(uuidHex, mc.getSkinManager().createLookup(profile, false));
		}));
		return DefaultPlayerSkin.get(id);
	}

	static UUID uuid(String hex) {
		if (hex == null || !hex.matches("[0-9a-fA-F]{32}")) return null;
		return UUID.fromString(hex.replaceFirst("(.{8})(.{4})(.{4})(.{4})(.{12})", "$1-$2-$3-$4-$5"));
	}
}
