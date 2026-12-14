package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import net.minecraft.client.gui.GuiGraphics;

/** A module that draws something on the HUD and can be dragged in the HUD editor. */
public abstract class HudModule extends Module {
	/** Position as a fraction of the screen (so it survives resizing), and size multiplier. */
	public double x, y;
	public double scale = 1.0;
	public final double defaultX, defaultY;
	public final BoolSetting background;

	protected HudModule(String id, String name, String description, boolean on, double x, double y) {
		this(id, name, description, Category.HUD, on, x, y);
	}

	protected HudModule(String id, String name, String description, Category cat, boolean on, double x, double y) {
		super(id, name, description, cat, on);
		this.x = this.defaultX = x;
		this.y = this.defaultY = y;
		this.background = add(new BoolSetting("background", "Background", true));
	}

	/** Unscaled size in GUI pixels. */
	public abstract int width();
	public abstract int height();

	/** Draws at (0,0); the caller has already moved and scaled. */
	public abstract void render(GuiGraphics g, boolean editing);

	/** Whether there's anything to show right now (editor always shows it). */
	public boolean visible() { return true; }

	public void resetPosition() { x = defaultX; y = defaultY; scale = 1.0; }

	/** Screen rectangle at the current position (GUI pixels). */
	private int[] rect(int sw, int sh) {
		return new int[] {screenX(sw), screenY(sh), (int) Math.ceil(width() * scale), (int) Math.ceil(height() * scale)};
	}

	private static boolean hits(int[] a, int[] b) {
		return a[0] < b[0] + b[2] + 2 && b[0] < a[0] + a[2] + 2 && a[1] < b[1] + b[3] + 2 && b[1] < a[1] + a[3] + 2;
	}

	private boolean overlapsOthers(int sw, int sh) {
		int[] me = rect(sw, sh);
		for (HudModule o : Modules.hud()) if (o != this && o.enabled && hits(me, o.rect(sw, sh))) return true;
		return false;
	}

	/** When switched on in the menu: if it would sit on top of another box, move it to the nearest free spot. */
	public void placeFree() {
		var win = net.minecraft.client.Minecraft.getInstance().getWindow();
		int sw = win.getGuiScaledWidth(), sh = win.getGuiScaledHeight();
		if (!overlapsOthers(sw, sh)) return;
		double ox = x, oy = y;
		int hh = (int) Math.ceil(height() * scale), ww = (int) Math.ceil(width() * scale);
		double[] cols = {defaultX, 0.005, 0.995, 0.5};
		for (double cx : cols) {
			x = cx;
			int start = (int) Math.round(defaultY * (sh - hh));
			for (int d = 0; d < sh; d += 3) {
				for (int sign : new int[] {1, -1}) {
					int top = start + d * sign;
					if (top < 2 || top > sh - hh - 2) continue;
					y = top / (double) Math.max(1, sh - hh);
					if (!overlapsOthers(sw, sh)) return;
				}
			}
		}
		x = ox; y = oy; // nowhere free: leave it where it was
	}

	public int screenX(int screenW) { return (int) Math.round(x * screenW - width() * scale * x); }
	public int screenY(int screenH) { return (int) Math.round(y * screenH - height() * scale * y); }
}
