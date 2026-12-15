package dev.mikraze.hud.cosmetics;

import dev.mikraze.hud.module.Modules;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription;
import net.minecraft.network.chat.MutableComponent;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.Identifier;

/** The animated Mikraze "M" shown after the names of Mikraze players (tab list). */
public final class TabBadge {
	private TabBadge() {}
	private static final FontDescription FONT = new FontDescription.Resource(Identifier.fromNamespaceAndPath("mikraze", "badge"));
	private static final int FRAMES = 8;

	/** One frame of the logo as text (glyphs U+E200..U+E207 in assets/mikraze/font/badge.json). */
	public static Component logo() {
		int frame = (int) (System.currentTimeMillis() / 120 % FRAMES);
		return Component.literal(String.valueOf((char) (0xE200 + frame))).withStyle(Style.EMPTY.withFont(FONT).withColor(0xFFFFFF));
	}

	/** name + " M" for Mikraze players, the name as it was for everyone else. */
	public static Component decorate(Component name, java.util.UUID id, String profileName) {
		if (!Modules.COSMETICS.enabled || !Modules.COSMETICS.tabLogo.get()) return name;
		if (!Wardrobe.isMikraze(id, profileName)) return name;
		MutableComponent out = name.copy();
		return out.append(Component.literal(" ")).append(logo());
	}
}
