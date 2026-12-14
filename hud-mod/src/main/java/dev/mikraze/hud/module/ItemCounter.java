package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.setting.ChoiceSetting;
import dev.mikraze.hud.util.Theme;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

/** Counts totems, pearls, gapples, arrows and more in your whole inventory. */
public class ItemCounter extends HudModule {
	private record Entry(BoolSetting on, Item icon, Item[] items) {}
	private final List<Entry> entries = new ArrayList<>();
	private final ChoiceSetting layout = add(new ChoiceSetting("layout", "Layout", "Vertical", List.of("Vertical", "Horizontal")));
	private final BoolSetting hideZero = add(new BoolSetting("hidezero", "Hide items you have none of", true));

	public ItemCounter() {
		super("itemcounter", "Item Counter", "Totems, pearls, gapples, arrows… counted across your inventory", Category.COMBAT, false, 0.995, 0.55);
		track("totems", "Totems", Items.TOTEM_OF_UNDYING, true);
		track("pearls", "Ender pearls", Items.ENDER_PEARL, true);
		track("gapples", "Golden apples", Items.GOLDEN_APPLE, true);
		track("egapples", "Enchanted apples", Items.ENCHANTED_GOLDEN_APPLE, false);
		track("arrows", "Arrows", Items.ARROW, true, Items.ARROW, Items.SPECTRAL_ARROW, Items.TIPPED_ARROW);
		track("crystals", "End crystals", Items.END_CRYSTAL, false);
		track("xp", "XP bottles", Items.EXPERIENCE_BOTTLE, false);
		track("wind", "Wind charges", Items.WIND_CHARGE, false);
		track("blocks", "Cobwebs", Items.COBWEB, false);
	}

	@Override public String keywords() { return "totem pearl gapple arrow inventory count pvp"; }

	private void track(String id, String name, Item icon, boolean def, Item... items) {
		entries.add(new Entry(add(new BoolSetting(id, name, def)), icon, items.length == 0 ? new Item[] {icon} : items));
	}

	private record Shown(ItemStack icon, int count) {}

	private List<Shown> shown(boolean editing) {
		List<Shown> out = new ArrayList<>();
		var p = Minecraft.getInstance().player;
		for (Entry e : entries) {
			if (!e.on().get()) continue;
			int n = p == null ? 0 : count(p.getInventory(), e.items());
			if (p == null || editing && n == 0) n = editing ? 3 : n;
			if (n == 0 && hideZero.get()) continue;
			out.add(new Shown(new ItemStack(e.icon()), n));
		}
		return out;
	}

	private static int count(Inventory inv, Item[] items) {
		int n = 0;
		for (int i = 0; i < inv.getContainerSize(); i++) {
			ItemStack s = inv.getItem(i);
			for (Item it : items) if (s.is(it)) { n += s.getCount(); break; }
		}
		return n;
	}

	private boolean horizontal() { return layout.get().equals("Horizontal"); }

	@Override public boolean visible() { return !shown(false).isEmpty(); }
	@Override public int width() {
		int n = Math.max(1, shown(true).size());
		return horizontal() ? n * 38 + 2 : 42;
	}
	@Override public int height() { return horizontal() ? 20 : Math.max(1, shown(true).size()) * 18 + 4; }

	@Override public void render(GuiGraphics g, boolean editing) {
		Font f = Minecraft.getInstance().font;
		List<Shown> list = shown(editing);
		if (background.get()) Theme.rect(g, 0, 0, width(), height(), HudTheme.bg(), HudTheme.radius());
		int x = 2, y = 2;
		for (Shown s : list) {
			g.renderItem(s.icon(), x + 1, y);
			g.drawString(f, String.valueOf(s.count()), x + 19, y + 4, s.count() == 0 ? Theme.BLAZE : HudTheme.value(), HudTheme.shadow());
			if (horizontal()) x += 38; else y += 18;
		}
	}
}
