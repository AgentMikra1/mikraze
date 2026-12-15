package dev.mikraze.hud.gui;

import java.util.Map;
import net.minecraft.client.gui.GuiGraphics;

/** Tiny 8x8 pixel icons drawn with fills (no textures needed). */
final class Icons {
	private Icons() {}

	private static final Map<String, String[]> ICONS = Map.ofEntries(
		Map.entry("single", new String[]{"..XXXX..", "..XXXX..", "..XXXX..", "...XX...", ".XXXXXX.", "X.XXXX.X", "..X..X..", "..X..X.."}),
		Map.entry("multi", new String[]{".XX..XX.", ".XX..XX.", "..X...X.", "XXXXXXXX", "XXXXXXXX", ".XX..XX.", ".X.X.X.X", ".X.X.X.X"}),
		Map.entry("realms", new String[]{"X.X..X.X", "XXX..XXX", "XXXXXXXX", ".XXXXXX.", ".XX..XX.", ".XX..XX.", ".XXXXXX.", "XXXXXXXX"}),
		Map.entry("mods", new String[]{"XXX.XXX.", "XXXXXXX.", "XXX.XXX.", ".X...X..", "XXX.XXX.", "XXXXXXX.", "XXX.XXX.", "........"}),
		Map.entry("options", new String[]{"...XX...", ".X.XX.X.", "..XXXX..", "XXX..XXX", "XXX..XXX", "..XXXX..", ".X.XX.X.", "...XX..."}),
		Map.entry("quit", new String[]{"...XX...", ".X.XX.X.", "X..XX..X", "X..XX..X", "X......X", "X......X", ".X....X.", "..XXXX.."}),
		Map.entry("mikraze", new String[]{"X......X", "XX....XX", "X.X..X.X", "X..XX..X", "X......X", "X......X", "X......X", "........"}),
		Map.entry("lang", new String[]{"..XXXX..", ".X.X..X.", "XXXXXXXX", "X..X...X", "X..X...X", "XXXXXXXX", ".X.X..X.", "..XXXX.."}),
		Map.entry("access", new String[]{"...XX...", "...XX...", "XXXXXXXX", "...XX...", "...XX...", "..X..X..", ".X....X.", "........"}),
		Map.entry("image", new String[]{"XXXXXXXX", "X......X", "X....X.X", "X......X", "X.X....X", "XXXX.X.X", "XXXXXXXX", "........"}),
		Map.entry("classic", new String[]{"XXXXXXXX", "X.X.X.XX", "XXXXXXXX", "X......X", "X.X..X.X", "X......X", "X..X...X", "XXXXXXXX"}));

	static void draw(GuiGraphics g, String name, int x, int y, int color) {
		String[] rows = ICONS.get(name);
		if (rows == null) return;
		for (int r = 0; r < rows.length; r++)
			for (int c = 0; c < rows[r].length(); c++)
				if (rows[r].charAt(c) == 'X') g.fill(x + c, y + r, x + c + 1, y + r + 1, color);
	}
}
