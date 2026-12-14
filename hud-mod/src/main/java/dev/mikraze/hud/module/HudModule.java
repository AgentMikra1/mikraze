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

	public int screenX(int screenW) { return (int) Math.round(x * screenW - width() * scale * x); }
	public int screenY(int screenH) { return (int) Math.round(y * screenH - height() * scale * y); }
}
