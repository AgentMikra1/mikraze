package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.setting.ChoiceSetting;
import dev.mikraze.hud.setting.SliderSetting;
import dev.mikraze.hud.util.Theme;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.world.level.GameType;
import net.minecraft.world.phys.EntityHitResult;
import net.minecraft.world.phys.HitResult;

/** Your own crosshair: style, size, gap, colour, outline. Replaces the vanilla one while on. */
public class Crosshair extends Module {
	public final ChoiceSetting style = add(new ChoiceSetting("style", "Style", "Cross", List.of("Cross", "Cross + dot", "Dot", "Circle", "Circle + dot", "T", "Square")));
	public final SliderSetting size = add(new SliderSetting("size", "Size", 5, 1, 15, 1, ""));
	public final SliderSetting gap = add(new SliderSetting("gap", "Gap", 2, 0, 8, 1, ""));
	public final SliderSetting thick = add(new SliderSetting("thickness", "Thickness", 1, 1, 4, 1, ""));
	public final ChoiceSetting color = add(new ChoiceSetting("color", "Colour", "White", List.of("White", "Fire", "Gold", "Green", "Aqua", "Red", "Pink", "Black")));
	public final BoolSetting outline = add(new BoolSetting("outline", "Black outline", true));
	public final BoolSetting enemy = add(new BoolSetting("enemy", "Red when aiming at a mob/player", true));
	public final BoolSetting thirdPerson = add(new BoolSetting("third", "Show in third person", false));

	public Crosshair() { super("crosshair", "Custom Crosshair", "Pick your own crosshair style, size and colour", Category.VISUAL, false); }

	@Override public String keywords() { return "aim reticle"; }

	private int col() {
		Minecraft mc = Minecraft.getInstance();
		HitResult hit = mc.hitResult;
		if (enemy.get() && hit instanceof EntityHitResult) return 0xFFFF3B3B;
		return switch (color.get()) {
			case "Fire" -> Theme.flowing(0, 0.3f);
			case "Gold" -> Theme.GOLD;
			case "Green" -> 0xFF5CFF6B;
			case "Aqua" -> 0xFF35E9FF;
			case "Red" -> 0xFFFF3B3B;
			case "Pink" -> 0xFFFF6FD0;
			case "Black" -> 0xFF000000;
			default -> 0xFFFFFFFF;
		};
	}

	/** Called by the replaced vanilla crosshair element. Returns false to let vanilla draw instead. */
	public boolean render(GuiGraphics g) {
		if (!enabled) return false;
		Minecraft mc = Minecraft.getInstance();
		if (mc.options.hideGui) return true;
		if (!mc.options.getCameraType().isFirstPerson() && !thirdPerson.get()) return true;
		if (mc.gameMode != null && mc.gameMode.getPlayerMode() == GameType.SPECTATOR) return true;
		int cx = g.guiWidth() / 2, cy = g.guiHeight() / 2;
		int s = (int) Math.round(size.get()), gp = (int) Math.round(gap.get()), t = (int) Math.round(thick.get());
		int c = col();
		String st = style.get();
		boolean ol = outline.get();
		int lo = t / 2, hi = t - lo; // thickness split around the centre pixel
		if (st.startsWith("Cross") || st.equals("T")) {
			if (!st.equals("T")) bar(g, cx - lo, cy - gp - s, cx + hi, cy - gp, c, ol);        // up
			bar(g, cx - lo, cy + gp + (t > 1 ? 0 : 1), cx + hi, cy + gp + s + (t > 1 ? 0 : 1), c, ol); // down
			bar(g, cx - gp - s, cy - lo, cx - gp, cy + hi, c, ol);                              // left
			bar(g, cx + gp + (t > 1 ? 0 : 1), cy - lo, cx + gp + s + (t > 1 ? 0 : 1), cy + hi, c, ol); // right
		}
		if (st.startsWith("Circle")) ring(g, cx, cy, gp + s / 2 + 1, t, c, ol);
		if (st.equals("Square")) {
			int r = gp + s / 2 + 1;
			bar(g, cx - r, cy - r, cx + r + 1, cy - r + t, c, ol);
			bar(g, cx - r, cy + r + 1 - t, cx + r + 1, cy + r + 1, c, ol);
			bar(g, cx - r, cy - r, cx - r + t, cy + r + 1, c, ol);
			bar(g, cx + r + 1 - t, cy - r, cx + r + 1, cy + r + 1, c, ol);
		}
		if (st.endsWith("dot") || st.equals("Dot")) bar(g, cx - lo, cy - lo, cx + hi, cy + hi, c, ol);
		return true;
	}

	private static void bar(GuiGraphics g, int x1, int y1, int x2, int y2, int c, boolean ol) {
		if (ol) g.fill(x1 - 1, y1 - 1, x2 + 1, y2 + 1, 0xB0000000);
		g.fill(x1, y1, x2, y2, c);
	}

	private static void ring(GuiGraphics g, int cx, int cy, int r, int t, int c, boolean ol) {
		for (int pass = ol ? 0 : 1; pass < 2; pass++) {
			double rin = r - t + 0.5 - (pass == 0 ? 1 : 0), rout = r + 0.5 + (pass == 0 ? 1 : 0);
			int col = pass == 0 ? 0xB0000000 : c;
			for (int y = -r - 2; y <= r + 2; y++)
				for (int x = -r - 2; x <= r + 2; x++) {
					double d = Math.sqrt(x * x + y * y);
					if (d >= rin && d <= rout) g.fill(cx + x, cy + y, cx + x + 1, cy + y + 1, col);
				}
		}
	}
}
