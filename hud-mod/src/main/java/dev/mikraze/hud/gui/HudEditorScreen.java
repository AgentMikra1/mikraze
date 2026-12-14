package dev.mikraze.hud.gui;

import dev.mikraze.hud.module.HudModule;
import dev.mikraze.hud.module.Modules;
import dev.mikraze.hud.util.Config;
import dev.mikraze.hud.util.Theme;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

/** Drag HUD elements around, scroll to resize, right-click to reset. */
public class HudEditorScreen extends Screen {
	private final Screen parent;
	private HudModule dragging, hovered;
	private double grabX, grabY;
	private boolean snapX, snapY;

	public HudEditorScreen(Screen parent) {
		super(Component.literal("Mikraze HUD editor"));
		this.parent = parent;
	}

	@Override public boolean isPauseScreen() { return false; }

	@Override public void renderBackground(GuiGraphics g, int mx, int my, float delta) {
		g.fill(0, 0, width, height, 0x60060306);
		for (int x = 0; x < width; x += 20) g.fill(x, 0, x + 1, height, 0x12FF5A1F);
		for (int y = 0; y < height; y += 20) g.fill(0, y, width, y + 1, 0x12FF5A1F);
	}

	@Override public void render(GuiGraphics g, int mx, int my, float delta) {
		super.render(g, mx, my, delta);
		Font f = font;
		hovered = null;
		if (snapX) g.fill(width / 2, 0, width / 2 + 1, height, Theme.alpha(Theme.GOLD, 0.6f));
		if (snapY) g.fill(0, height / 2, width, height / 2 + 1, Theme.alpha(Theme.GOLD, 0.6f));
		for (HudModule m : Modules.hud()) {
			if (!m.enabled) continue;
			int x = m.screenX(width), y = m.screenY(height);
			int w = (int) Math.round(m.width() * m.scale), h = (int) Math.round(m.height() * m.scale);
			boolean hov = dragging == m || (dragging == null && mx >= x && mx < x + w && my >= y && my < y + h);
			if (hov) hovered = m;
			g.pose().pushMatrix();
			g.pose().translate(x, y);
			g.pose().scale((float) m.scale, (float) m.scale);
			m.render(g, true);
			g.pose().popMatrix();
			if (hov) Theme.glow(g, x, y, w, h, Theme.EMBER, 0.7f);
			dashed(g, x - 2, y - 2, w + 4, h + 4, hov ? 1f : 0.45f);
			if (hov) {
				String label = m.name + "  " + Math.round(m.scale * 100) + "%";
				int ly = y - 13 < 2 ? y + h + 4 : y - 13;
				Theme.rect(g, x - 2, ly - 1, f.width(label) + 8, 11, 0xE0100A0D, 3);
				g.drawString(f, label, x + 2, ly + 1, Theme.GOLD, false);
			}
		}
		// Top bar
		String title = "HUD EDITOR";
		int tw = f.width(title);
		Theme.rect(g, width / 2 - 120, 6, 240, 34, 0xE0100A0D, 6);
		Theme.fireOutline(g, width / 2 - 120, 6, 240, 34, Theme.time() * 0.2f, 0.8f);
		Theme.fireText(g, title, width / 2 - tw / 2, 12, 0.3f, true, 1f);
		String hint = "Drag · scroll to resize · right-click to reset";
		g.drawString(f, hint, width / 2 - f.width(hint) / 2, 26, Theme.MUTED, false);
		button(g, "Done", width / 2 - 55, height - 28, 50, mx, my);
		button(g, "Reset all", width / 2 + 5, height - 28, 50, mx, my);
	}

	private void button(GuiGraphics g, String s, int x, int y, int w, int mx, int my) {
		boolean hov = mx >= x && mx < x + w && my >= y && my < y + 18;
		Theme.rect(g, x, y, w, 18, hov ? 0xE0FF5A1F : 0xE0100A0D, 4);
		Theme.fireOutline(g, x, y, w, 18, Theme.time() * 0.2f, 0.7f);
		g.drawString(font, s, x + (w - font.width(s)) / 2, y + 5, hov ? 0xFF1A0606 : Theme.TEXT, false);
	}

	private void dashed(GuiGraphics g, int x, int y, int w, int h, float a) {
		float sh = Theme.time() * 0.3f;
		for (int i = 0; i < w; i += 6) {
			int c = Theme.alpha(Theme.fire(sh + i / 200f), a);
			g.fill(x + i, y, Math.min(x + i + 3, x + w), y + 1, c);
			g.fill(x + i, y + h - 1, Math.min(x + i + 3, x + w), y + h, c);
		}
		for (int i = 0; i < h; i += 6) {
			int c = Theme.alpha(Theme.fire(sh + i / 200f), a);
			g.fill(x, y + i, x + 1, Math.min(y + i + 3, y + h), c);
			g.fill(x + w - 1, y + i, x + w, Math.min(y + i + 3, y + h), c);
		}
	}

	/** The enabled HUD element under the mouse (topmost wins). */
	private HudModule at(double mx, double my) {
		HudModule found = null;
		for (HudModule m : Modules.hud()) {
			if (!m.enabled) continue;
			int x = m.screenX(width), y = m.screenY(height);
			double w = m.width() * m.scale, h = m.height() * m.scale;
			if (mx >= x && mx < x + w && my >= y && my < y + h) found = m;
		}
		return found;
	}

	@Override public boolean mouseClicked(MouseButtonEvent e, boolean doubleClick) {
		double mx = e.x(), my = e.y();
		hovered = at(mx, my);
		if (my >= height - 28 && my < height - 10) {
			if (mx >= width / 2.0 - 55 && mx < width / 2.0 - 5) { onClose(); return true; }
			if (mx >= width / 2.0 + 5 && mx < width / 2.0 + 55) {
				for (HudModule m : Modules.hud()) m.resetPosition();
				Config.save();
				return true;
			}
		}
		if (hovered != null) {
			if (e.button() == 1) { hovered.resetPosition(); Config.save(); return true; }
			if (e.button() == 0) {
				dragging = hovered;
				grabX = mx - dragging.screenX(width);
				grabY = my - dragging.screenY(height);
				return true;
			}
		}
		return super.mouseClicked(e, doubleClick);
	}

	@Override public boolean mouseDragged(MouseButtonEvent e, double dx, double dy) {
		if (dragging == null) return super.mouseDragged(e, dx, dy);
		double w = dragging.width() * dragging.scale, h = dragging.height() * dragging.scale;
		double left = e.x() - grabX, top = e.y() - grabY;
		// Snap to the screen centre lines.
		snapX = Math.abs(left + w / 2 - width / 2.0) < 4;
		snapY = Math.abs(top + h / 2 - height / 2.0) < 4;
		if (snapX) left = width / 2.0 - w / 2;
		if (snapY) top = height / 2.0 - h / 2;
		left = Math.max(0, Math.min(width - w, left));
		top = Math.max(0, Math.min(height - h, top));
		dragging.x = width - w > 0 ? left / (width - w) : 0;
		dragging.y = height - h > 0 ? top / (height - h) : 0;
		return true;
	}

	@Override public boolean mouseReleased(MouseButtonEvent e) {
		if (dragging != null) { dragging = null; snapX = snapY = false; Config.save(); return true; }
		return super.mouseReleased(e);
	}

	@Override public boolean mouseScrolled(double mx, double my, double dx, double dy) {
		hovered = at(mx, my);
		if (hovered != null) {
			hovered.scale = Math.max(0.5, Math.min(2.5, Math.round((hovered.scale + dy * 0.1) * 10) / 10.0));
			Config.save();
			return true;
		}
		return false;
	}

	@Override public boolean keyPressed(KeyEvent e) { return super.keyPressed(e); }

	@Override public void onClose() {
		Config.save();
		minecraft.setScreen(parent);
	}
}
