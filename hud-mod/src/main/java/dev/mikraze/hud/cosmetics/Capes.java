package dev.mikraze.hud.cosmetics;

import java.util.HashMap;
import java.util.Map;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.core.ClientAsset;
import net.minecraft.resources.Identifier;

/**
 * Cape textures (assets/mikraze/textures/cosmetics/capes). Simple animated capes swap whole files 10 times
 * a second. HD capes are a cloth (id_base) with a sheet of glowing frames on top (id_glow); made by art/dune_capes.py.
 */
public final class Capes {
	private Capes() {}
	private static final Map<String, ClientAsset.ResourceTexture> CACHE = new HashMap<>();
	private static final Map<String, Identifier> FILES = new HashMap<>();

	/** HD glow sheets: 8 frames per row, each 160x256 (or 40x64 in the small sheet). */
	static final int SHEET_COLS = 8;

	public static ClientAsset.ResourceTexture texture(Catalog.Item cape) {
		String name = cape.frames() > 1 && !cape.hd() ? cape.id() + "_" + (System.currentTimeMillis() / 100 % cape.frames()) : cape.id();
		return CACHE.computeIfAbsent(name, n -> new ClientAsset.ResourceTexture(
			Identifier.fromNamespaceAndPath("mikraze", "cosmetics/capes/" + n), path(n)));
	}

	private static Identifier path(String n) {
		return FILES.computeIfAbsent(n, k -> Identifier.fromNamespaceAndPath("mikraze", "textures/cosmetics/capes/" + k + ".png"));
	}

	/** The texture file, for drawing a cape in menus. */
	public static Identifier file(Catalog.Item cape) { return texture(cape).texturePath(); }

	static Identifier base(Catalog.Item cape) { return path(cape.id() + "_base"); }
	static Identifier glow(Catalog.Item cape, boolean small) { return path(cape.id() + (small ? "_glow_small" : "_glow")); }

	/** Which frame of an HD cape shows right now. */
	static int frame(Catalog.Item cape) {
		long loop = cape.frames() * 1000L / cape.fps();
		return (int) (System.currentTimeMillis() % loop * cape.fps() / 1000) % cape.frames();
	}

	static int rows(Catalog.Item cape) { return (cape.frames() + SHEET_COLS - 1) / SHEET_COLS; }

	/** Draws the outside of a cape in a menu. */
	public static void draw(GuiGraphics g, Catalog.Item cape, int x, int y, int w, int h) {
		if (!cape.hd()) {
			g.blit(RenderPipelines.GUI_TEXTURED, file(cape), x, y, 1, 1, w, h, 10, 16, 64, 32);
			return;
		}
		g.blit(RenderPipelines.GUI_TEXTURED, base(cape), x, y, 0, 0, w, h, 160, 256, 160, 256);
		boolean small = w <= 20;
		int fw = small ? 40 : 160, fh = small ? 64 : 256, f = frame(cape);
		g.blit(RenderPipelines.GUI_TEXTURED, glow(cape, small), x, y, f % SHEET_COLS * fw, f / SHEET_COLS * fh, w, h, fw, fh, SHEET_COLS * fw, rows(cape) * fh);
	}
}
