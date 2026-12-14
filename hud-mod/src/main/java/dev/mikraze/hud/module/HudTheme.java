package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.setting.ChoiceSetting;
import dev.mikraze.hud.setting.SliderSetting;
import dev.mikraze.hud.util.Theme;
import java.util.List;
import net.minecraft.client.gui.GuiGraphics;

/** One place to change how every HUD box looks: accent colour, text colour, background. */
public class HudTheme extends Module {
	public final ChoiceSetting accent = add(new ChoiceSetting("accent", "Accent", "Fire",
		List.of("Fire", "Gold", "Ice", "Aqua", "Lime", "Pink", "Purple", "White", "Rainbow")));
	public final ChoiceSetting valueColor = add(new ChoiceSetting("values", "Value colour", "White", List.of("White", "Accent", "Gray")));
	public final SliderSetting opacity = add(new SliderSetting("opacity", "Background", 56, 0, 100, 5, "%"));
	public final BoolSetting bar = add(new BoolSetting("bar", "Accent bar", true));
	public final BoolSetting shadow = add(new BoolSetting("shadow", "Text shadow", true));
	public final BoolSetting rounded = add(new BoolSetting("rounded", "Rounded corners", true));

	public HudTheme() { super("hudtheme", "HUD Theme", "Accent colour, text colour and background for every HUD box", Category.HUD, false); }

	@Override public String keywords() { return "color colour style opacity background"; }

	private static HudTheme t() { return Modules.HUD_THEME; }
	private static boolean on() { return t().enabled; }

	/** Background colour of HUD boxes. */
	public static int bg() {
		if (!on()) return 0x90100A0D;
		int a = (int) Math.round(t().opacity.get() / 100.0 * 255);
		return a << 24 | 0x100A0D;
	}

	public static int radius() { return on() && !t().rounded.get() ? 0 : 3; }
	public static boolean shadow() { return !on() || t().shadow.get(); }
	public static boolean showBar() { return !on() || t().bar.get(); }

	/** Accent colour at position p (0..1) along a line of text. */
	public static int accent(float p) {
		if (!on()) return Theme.flowing(p, 0.25f);
		return switch (t().accent.get()) {
			case "Gold" -> Theme.lerpColor(0xFFFFC23D, 0xFFFFE08A, wave(p));
			case "Ice" -> Theme.lerpColor(0xFF9BE7FF, 0xFFE6F8FF, wave(p));
			case "Aqua" -> Theme.lerpColor(0xFF2EE6D6, 0xFF7CF5FF, wave(p));
			case "Lime" -> Theme.lerpColor(0xFF7CFF4F, 0xFFD4FF6B, wave(p));
			case "Pink" -> Theme.lerpColor(0xFFFF5FBF, 0xFFFFA3DA, wave(p));
			case "Purple" -> Theme.lerpColor(0xFFA66BFF, 0xFFD7B8FF, wave(p));
			case "White" -> 0xFFFFFFFF;
			case "Rainbow" -> 0xFF000000 | java.awt.Color.HSBtoRGB((p * 0.6f + Theme.time() * 0.12f) % 1f, 0.6f, 1f);
			default -> Theme.flowing(p, 0.25f);
		};
	}

	private static float wave(float p) { return (float) (0.5 + 0.5 * Math.sin((p * 6 + Theme.time() * 1.6) )); }

	public static int value() {
		if (!on()) return Theme.TEXT;
		return switch (t().valueColor.get()) {
			case "Accent" -> accent(0.4f);
			case "Gray" -> 0xFFC8C8C8;
			default -> 0xFFFFFFFF;
		};
	}

	/** Draws text in the accent colour, letter by letter; returns its width. */
	public static int accentText(GuiGraphics g, String s, int x, int y) {
		var f = net.minecraft.client.Minecraft.getInstance().font;
		int cx = x;
		for (int i = 0; i < s.length(); i++) {
			String c = String.valueOf(s.charAt(i));
			g.drawString(f, c, cx, y, accent(i * 0.06f), shadow());
			cx += f.width(c);
		}
		return cx - x;
	}

	/** The standard HUD box background (+ accent bar on the left). */
	public static void box(GuiGraphics g, int w, int h) {
		Theme.rect(g, 0, 0, w, h, bg(), radius());
		if (showBar()) Theme.rect(g, 0, 2, 2, h - 4, accent(0), 1);
	}
}
