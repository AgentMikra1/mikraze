package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.util.Theme;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;

/** WASD, mouse buttons and space, lighting up with fire when pressed. */
public class Keystrokes extends HudModule {
	private final BoolSetting mouse = add(new BoolSetting("mouse", "Mouse buttons + CPS", true));
	private final BoolSetting space = add(new BoolSetting("space", "Space bar", true));
	private static final int K = 22, G = 2;
	private final float[] glow = new float[7];
	private long last = System.nanoTime();

	public Keystrokes() { super("keystrokes", "Keystrokes", "Shows the keys and mouse buttons you press", true, 0.005, 0.42); }

	@Override public int width() { return K * 3 + G * 2; }
	@Override public int height() {
		int h = K * 2 + G;
		if (mouse.get()) h += G + K;
		if (space.get()) h += G + 12;
		return h;
	}

	@Override public void render(GuiGraphics g, boolean editing) {
		Options o = Minecraft.getInstance().options;
		long now = System.nanoTime();
		float dt = Math.min(0.1f, (now - last) / 1e9f);
		last = now;
		int y = 0;
		key(g, 0, K + G, 0, "W", o.keyUp, dt);
		y = K + G;
		key(g, 1, 0, y, "A", o.keyLeft, dt);
		key(g, 2, K + G, y, "S", o.keyDown, dt);
		key(g, 3, (K + G) * 2, y, "D", o.keyRight, dt);
		y += K + G;
		int half = (width() - G) / 2;
		if (mouse.get()) {
			box(g, 4, 0, y, half, K, "LMB", CpsTracker.left() + " CPS", o.keyAttack.isDown(), dt);
			box(g, 5, half + G, y, width() - half - G, K, "RMB", CpsTracker.right() + " CPS", o.keyUse.isDown(), dt);
			y += K + G;
		}
		if (space.get()) {
			boolean down = o.keyJump.isDown();
			glow[6] = Theme.approach(glow[6], down ? 1 : 0, dt * 14);
			drawKeyBg(g, 0, y, width(), 12, glow[6]);
			int bar = width() / 3;
			g.fill(bar, y + 5, width() - bar, y + 7, glow[6] > 0.5f ? 0xFF1A0606 : Theme.TEXT);
		}
	}

	private void key(GuiGraphics g, int idx, int x, int y, String label, KeyMapping km, float dt) {
		box(g, idx, x, y, K, K, label, null, km.isDown(), dt);
	}

	private void box(GuiGraphics g, int idx, int x, int y, int w, int h, String label, String sub, boolean down, float dt) {
		glow[idx] = Theme.approach(glow[idx], down ? 1 : 0, dt * 14);
		drawKeyBg(g, x, y, w, h, glow[idx]);
		Font f = Minecraft.getInstance().font;
		int color = glow[idx] > 0.5f ? 0xFF1A0606 : Theme.TEXT;
		if (sub == null) {
			g.drawString(f, label, x + (w - f.width(label)) / 2, y + (h - 8) / 2, color, glow[idx] <= 0.5f);
		} else {
			g.pose().pushMatrix();
			g.drawString(f, label, x + (w - f.width(label)) / 2, y + 3, color, glow[idx] <= 0.5f);
			g.pose().translate(x + w / 2f, y + 14);
			g.pose().scale(0.65f, 0.65f);
			g.drawString(f, sub, -f.width(sub) / 2, 0, color, false);
			g.pose().popMatrix();
		}
	}

	private void drawKeyBg(GuiGraphics g, int x, int y, int w, int h, float t) {
		if (background.get() || t > 0.01f) Theme.rect(g, x, y, w, h, background.get() ? HudTheme.bg() : 0, HudTheme.radius());
		if (t > 0.01f) {
			for (int i = 0; i < w; i++) {
				g.fill(x + i, y + (i == 0 || i == w - 1 ? 1 : 0), x + i + 1, y + h - (i == 0 || i == w - 1 ? 1 : 0),
					Theme.alpha(HudTheme.accent((float) i / w * 0.4f), t));
			}
		}
	}
}
