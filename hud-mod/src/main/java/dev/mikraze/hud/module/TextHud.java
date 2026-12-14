package dev.mikraze.hud.module;

import dev.mikraze.hud.util.Theme;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;

/** A HUD module that shows "LABEL value" lines in a small Mikraze box. */
public abstract class TextHud extends HudModule {
	protected record Line(String label, String value) {}

	protected TextHud(String id, String name, String description, boolean on, double x, double y) {
		super(id, name, description, on, x, y);
	}

	protected TextHud(String id, String name, String description, Category cat, boolean on, double x, double y) {
		super(id, name, description, cat, on, x, y);
	}

	protected abstract List<Line> lines(boolean editing);

	private static final int PAD = 5, GAP = 4;

	private Font font() { return Minecraft.getInstance().font; }

	@Override public int width() {
		Font f = font();
		int w = 0;
		for (Line l : lines(true)) {
			int lw = (l.label().isEmpty() ? 0 : f.width(l.label()) + GAP) + f.width(l.value());
			w = Math.max(w, lw);
		}
		return w + PAD * 2 + 2;
	}

	@Override public int height() { return lines(true).size() * 11 + PAD * 2 - 2; }

	@Override public void render(GuiGraphics g, boolean editing) {
		Font f = font();
		List<Line> ls = lines(editing);
		int w = width(), h = ls.size() * 11 + PAD * 2 - 2;
		if (background.get()) {
			Theme.rect(g, 0, 0, w, h, 0x90100A0D, 3);
			Theme.rect(g, 0, 2, 2, h - 4, Theme.flowing(0, 0.2f), 1);
		}
		int y = PAD;
		for (Line l : ls) {
			int x = PAD + 2;
			if (!l.label().isEmpty()) {
				x += Theme.fireText(g, l.label(), x, y, 0.25f, true, 1f) + GAP;
			}
			g.drawString(f, l.value(), x, y, Theme.TEXT, true);
			y += 11;
		}
	}
}
