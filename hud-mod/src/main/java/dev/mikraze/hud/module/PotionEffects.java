package dev.mikraze.hud.module;

import dev.mikraze.hud.util.Theme;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.effect.MobEffectUtil;

/** Active potion effects with level and time left. */
public class PotionEffects extends HudModule {
	private record Row(String name, String time, int color) {}
	private static final String[] ROMAN = {"", " II", " III", " IV", " V", " VI", " VII", " VIII", " IX", " X"};

	/** Hides the vanilla effect icons in the top right while this module is on. */
	public final dev.mikraze.hud.setting.BoolSetting hideVanilla = add(new dev.mikraze.hud.setting.BoolSetting("hidevanilla", "Hide vanilla icons", true));

	public PotionEffects() { super("potions", "Potion Effects", "Active effects and time left", true, 0.995, 0.30); }

	private List<Row> rows(boolean editing) {
		Minecraft mc = Minecraft.getInstance();
		List<Row> out = new ArrayList<>();
		if (mc.player != null) {
			float tickrate = mc.level != null ? mc.level.tickRateManager().tickrate() : 20f;
			for (MobEffectInstance e : mc.player.getActiveEffects()) {
				int amp = e.getAmplifier();
				String lvl = amp >= 0 && amp < ROMAN.length ? ROMAN[amp] : " " + (amp + 1);
				String name = e.getEffect().value().getDisplayName().getString() + lvl;
				String time = e.isInfiniteDuration() ? "∞" : MobEffectUtil.formatDuration(e, 1.0f, tickrate).getString();
				out.add(new Row(name, time, 0xFF000000 | e.getEffect().value().getColor()));
			}
		}
		if (out.isEmpty() && editing) {
			out.add(new Row("Speed II", "1:30", 0xFF33EBFF));
			out.add(new Row("Strength", "0:45", 0xFFFFC700));
		}
		return out;
	}

	@Override public boolean visible() { return !rows(false).isEmpty(); }

	@Override public int width() {
		Font f = Minecraft.getInstance().font;
		int w = 60;
		for (Row r : rows(true)) w = Math.max(w, 12 + f.width(r.name()) + 8 + f.width(r.time()) + 6);
		return w;
	}

	@Override public int height() { return rows(true).size() * 11 + 8; }

	@Override public void render(GuiGraphics g, boolean editing) {
		Font f = Minecraft.getInstance().font;
		List<Row> rs = rows(editing);
		int w = width();
		if (background.get()) Theme.rect(g, 0, 0, w, rs.size() * 11 + 8, HudTheme.bg(), HudTheme.radius());
		int y = 4;
		for (Row r : rs) {
			Theme.rect(g, 4, y + 1, 5, 6, r.color(), 1);
			g.drawString(f, r.name(), 12, y, HudTheme.value(), HudTheme.shadow());
			HudTheme.accentText(g, r.time(), w - 4 - f.width(r.time()), y);
			y += 11;
		}
	}
}
