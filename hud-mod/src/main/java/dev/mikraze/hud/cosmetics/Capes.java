package dev.mikraze.hud.cosmetics;

import java.util.HashMap;
import java.util.Map;
import net.minecraft.core.ClientAsset;
import net.minecraft.resources.Identifier;

/** Cape textures (assets/mikraze/textures/cosmetics/capes). Animated capes swap frames 10 times a second. */
public final class Capes {
	private Capes() {}
	private static final Map<String, ClientAsset.ResourceTexture> CACHE = new HashMap<>();

	public static ClientAsset.ResourceTexture texture(Catalog.Item cape) {
		String name = cape.frames() > 1 ? cape.id() + "_" + (System.currentTimeMillis() / 100 % cape.frames()) : cape.id();
		return CACHE.computeIfAbsent(name, n -> new ClientAsset.ResourceTexture(
			Identifier.fromNamespaceAndPath("mikraze", "cosmetics/capes/" + n),
			Identifier.fromNamespaceAndPath("mikraze", "textures/cosmetics/capes/" + n + ".png")));
	}

	/** The texture file, for drawing a cape in menus. */
	public static Identifier file(Catalog.Item cape) { return texture(cape).texturePath(); }
}
