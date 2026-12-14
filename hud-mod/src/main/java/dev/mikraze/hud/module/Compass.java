package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.util.Theme;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.util.Mth;

/** A compass strip like Lunar's Direction HUD. */
public class Compass extends HudModule {
	private final BoolSetting degrees = add(new BoolSetting("degrees", "Show degrees", true));
	private static final String[] NAMES = {"S", "SW", "W", "NW", "N", "NE", "E", "SE"};
	private static final int W = 150, H = 24;

	public Compass() { super("compass", "Direction HUD", "A compass strip showing which way you face", false, 0.5, 0.015); }

	@Override public String keywords() { return "compass heading yaw"; }
	@Override public int width() { return W; }
	@Override public int height() { return degrees.get() ? H : 16; }

	@Override public void render(GuiGraphics g, boolean editing) {
		Font f = Minecraft.getInstance().font;
		var p = Minecraft.getInstance().player;
		float yaw = p == null ? 180f : Mth.wrapDegrees(p.getYRot());
		int h = height();
		if (background.get()) Theme.rect(g, 0, 0, W, h, HudTheme.bg(), HudTheme.radius());
		g.enableScissor(0, 0, W, 16);
		// 1 pixel per degree; minecraft yaw 0 = south
		for (int a = -180; a < 540; a += 15) {
			float dx = Mth.wrapDegrees(a - yaw);
			int x = Math.round(W / 2f + dx);
			if (x < 2 || x > W - 2) continue;
			int idx = Math.floorMod(a, 360) / 45;
			if (Math.floorMod(a, 45) == 0) {
				String n = NAMES[idx];
				boolean cardinal = n.length() == 1;
				int col = cardinal ? (n.equals("N") ? Theme.BLAZE : HudTheme.value()) : 0xFFB0A8A4;
				g.drawString(f, n, x - f.width(n) / 2, 4, col, HudTheme.shadow());
			} else {
				g.fill(x, 6, x + 1, 10, 0x90FFFFFF);
			}
		}
		g.disableScissor();
		// centre marker
		g.fill(W / 2, 0, W / 2 + 1, 3, HudTheme.accent(0));
		g.fill(W / 2 - 1, 0, W / 2 + 2, 1, HudTheme.accent(0));
		if (degrees.get()) {
			String d = Math.floorMod(Math.round(yaw + 180), 360) + "°";
			HudTheme.accentText(g, d, (W - f.width(d)) / 2, 14);
		}
	}
}
