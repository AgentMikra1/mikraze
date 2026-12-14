package dev.mikraze.hud.util;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;

/** The Mikraze "blaze" look: fire gradients, dark glass panels, glow. */
public final class Theme {
	private Theme() {}

	public static final int BLAZE = 0xFFFF2D55;
	public static final int EMBER = 0xFFFF5A1F;
	public static final int GOLD = 0xFFFFC23D;
	public static final int TEXT = 0xFFFFF4EE;
	public static final int MUTED = 0xFFB59A92;
	public static final int DIM = 0xFF7D6660;
	public static final int PANEL = 0xF0100A0D;
	public static final int CARD = 0xCC1D1216;
	public static final int CARD_HOVER = 0xE02A171C;
	public static final int EDGE = 0x40FF7846;

	private static final int[] STOPS = {BLAZE, EMBER, GOLD, EMBER, BLAZE};

	public static float time() { return (System.nanoTime() / 1_000_000L % 1_000_000L) / 1000f; }

	public static int lerpColor(int a, int b, float t) {
		t = Math.max(0, Math.min(1, t));
		int aa = a >>> 24, ar = a >> 16 & 255, ag = a >> 8 & 255, ab = a & 255;
		int ba = b >>> 24, br = b >> 16 & 255, bg = b >> 8 & 255, bb = b & 255;
		return (int) (aa + (ba - aa) * t) << 24 | (int) (ar + (br - ar) * t) << 16 | (int) (ag + (bg - ag) * t) << 8 | (int) (ab + (bb - ab) * t);
	}

	/** Fire colour at position p (0..1, wraps). */
	public static int fire(float p) {
		p = p - (float) Math.floor(p);
		float s = p * (STOPS.length - 1);
		int i = Math.min((int) s, STOPS.length - 2);
		return lerpColor(STOPS[i], STOPS[i + 1], s - i);
	}

	/** Fire colour that slowly flows over time. */
	public static int flowing(float p, float speed) { return fire(p + time() * speed); }

	public static int alpha(int color, float a) {
		int base = color >>> 24;
		return ((int) (base * Math.max(0, Math.min(1, a))) << 24) | (color & 0xFFFFFF);
	}

	/** Rounded rectangle made of plain fills (cheap, no textures). */
	public static void rect(GuiGraphics g, int x, int y, int w, int h, int color, int r) {
		if (w <= 0 || h <= 0) return;
		r = Math.min(r, Math.min(w, h) / 2);
		if (r <= 0) { g.fill(x, y, x + w, y + h, color); return; }
		g.fill(x, y + r, x + w, y + h - r, color);
		for (int i = 0; i < r; i++) {
			int inset = r - (int) Math.round(Math.sqrt(r * r - (r - i - 0.5) * (r - i - 0.5)));
			g.fill(x + inset, y + i, x + w - inset, y + i + 1, color);
			g.fill(x + inset, y + h - i - 1, x + w - inset, y + h - i, color);
		}
	}

	/** Left-to-right fire gradient (drawn as thin columns). */
	public static void fireBar(GuiGraphics g, int x, int y, int w, int h, float shift, float alpha) {
		int step = Math.max(1, w / 120);
		for (int i = 0; i < w; i += step) {
			g.fill(x + i, y, Math.min(x + i + step, x + w), y + h, alpha(fire(shift + (float) i / Math.max(1, w) * 0.5f), alpha));
		}
	}

	/** 1px fire outline around a rectangle. */
	public static void fireOutline(GuiGraphics g, int x, int y, int w, int h, float shift, float alpha) {
		fireBar(g, x + 2, y, w - 4, 1, shift, alpha);
		fireBar(g, x + 2, y + h - 1, w - 4, 1, shift + 0.5f, alpha);
		g.fill(x, y + 2, x + 1, y + h - 2, alpha(fire(shift), alpha));
		g.fill(x + w - 1, y + 2, x + w, y + h - 2, alpha(fire(shift + 0.5f), alpha));
		g.fill(x + 1, y + 1, x + 2, y + 2, alpha(fire(shift), alpha));
		g.fill(x + w - 2, y + 1, x + w - 1, y + 2, alpha(fire(shift + 0.5f), alpha));
		g.fill(x + 1, y + h - 2, x + 2, y + h - 1, alpha(fire(shift), alpha));
		g.fill(x + w - 2, y + h - 2, x + w - 1, y + h - 1, alpha(fire(shift + 0.5f), alpha));
	}

	/** Soft glow: a few stacked translucent rounded rects. */
	public static void glow(GuiGraphics g, int x, int y, int w, int h, int color, float strength) {
		for (int i = 4; i >= 1; i--) {
			rect(g, x - i * 2, y - i * 2, w + i * 4, h + i * 4, alpha(color, 0.06f * strength * (5 - i)), 4 + i * 2);
		}
	}

	/** Text with a moving fire gradient, letter by letter. */
	public static int fireText(GuiGraphics g, String s, int x, int y, float speed, boolean shadow, float alpha) {
		Font f = Minecraft.getInstance().font;
		int cx = x;
		for (int i = 0; i < s.length(); i++) {
			String c = String.valueOf(s.charAt(i));
			g.drawString(f, c, cx, y, alpha(flowing(i * 0.06f, speed), alpha), shadow);
			cx += f.width(c);
		}
		return cx - x;
	}

	private static final String[] M = {"X.....X", "XX...XX", "X.X.X.X", "X..X..X", "X.....X", "X.....X", "X.....X"};

	/** The pixel "M" logo. */
	public static void logo(GuiGraphics g, int x, int y, int px, float alpha) {
		for (int r = 0; r < M.length; r++)
			for (int c = 0; c < 7; c++)
				if (M[r].charAt(c) == 'X')
					g.fill(x + c * px, y + r * px, x + (c + 1) * px, y + (r + 1) * px, alpha(flowing(c * 0.08f + r * 0.03f, 0.25f), alpha));
	}

	public static float easeOutBack(float t) {
		float c1 = 1.70158f, c3 = c1 + 1;
		return 1 + c3 * (float) Math.pow(t - 1, 3) + c1 * (float) Math.pow(t - 1, 2);
	}

	public static float approach(float cur, float target, float speed) {
		return cur + (target - cur) * Math.min(1f, speed);
	}
}
