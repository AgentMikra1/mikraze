package dev.mikraze.hud.module;

import dev.mikraze.hud.util.Theme;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.resources.Identifier;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

/** Items on cooldown (ender pearls, chorus fruit, shields, wind charges…) with a draining bar. */
public class Cooldowns extends HudModule {
	public Cooldowns() { super("cooldowns", "Cooldowns", "Ender pearl, shield and other item cooldowns", Category.COMBAT, false, 0.5, 0.70); }

	@Override public String keywords() { return "pearl cooldown timer"; }

	private record Row(ItemStack item, float left) {}

	private List<Row> rows(boolean editing) {
		List<Row> out = new ArrayList<>();
		var p = Minecraft.getInstance().player;
		if (p != null) {
			Set<Identifier> seen = new HashSet<>();
			var cd = p.getCooldowns();
			var inv = p.getInventory();
			for (int i = 0; i < inv.getContainerSize(); i++) {
				ItemStack s = inv.getItem(i);
				if (s.isEmpty() || !cd.isOnCooldown(s)) continue;
				if (!seen.add(cd.getCooldownGroup(s))) continue;
				out.add(new Row(s, cd.getCooldownPercent(s, 0f)));
			}
		}
		if (out.isEmpty() && editing) {
			out.add(new Row(new ItemStack(Items.ENDER_PEARL), 0.6f));
			out.add(new Row(new ItemStack(Items.SHIELD), 0.3f));
		}
		return out;
	}

	@Override public boolean visible() { return !rows(false).isEmpty(); }
	@Override public int width() { return 70; }
	@Override public int height() { return Math.max(1, rows(true).size()) * 18 + 4; }

	@Override public void render(GuiGraphics g, boolean editing) {
		List<Row> rs = rows(editing);
		if (background.get()) Theme.rect(g, 0, 0, width(), height(), HudTheme.bg(), HudTheme.radius());
		int y = 2;
		for (Row r : rs) {
			g.renderItem(r.item(), 3, y);
			int bw = 44, bx = 22, by = y + 7;
			Theme.rect(g, bx, by, bw, 4, 0x40FFFFFF, 2);
			int fill = Math.round(bw * r.left());
			for (int i = 0; i < fill; i++) g.fill(bx + i, by, bx + i + 1, by + 4, HudTheme.accent(i / (float) bw * 0.5f));
			y += 18;
		}
	}
}
