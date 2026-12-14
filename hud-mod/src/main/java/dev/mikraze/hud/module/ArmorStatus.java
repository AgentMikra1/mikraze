package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.util.Theme;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

/** Your armour (and held item) with durability. */
public class ArmorStatus extends HudModule {
	private final BoolSetting durability = add(new BoolSetting("durability", "Durability", true));
	private final BoolSetting held = add(new BoolSetting("held", "Held item", true));
	private static final EquipmentSlot[] SLOTS = {EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS, EquipmentSlot.FEET};

	public ArmorStatus() { super("armor", "Armor Status", "Armour pieces and their durability", true, 0.995, 0.75); }

	private List<ItemStack> items(boolean editing) {
		List<ItemStack> out = new ArrayList<>();
		LocalPlayer p = Minecraft.getInstance().player;
		if (p == null || editing && isEmpty(p)) {
			out.add(new ItemStack(Items.NETHERITE_HELMET));
			out.add(new ItemStack(Items.NETHERITE_CHESTPLATE));
			out.add(new ItemStack(Items.NETHERITE_LEGGINGS));
			out.add(new ItemStack(Items.NETHERITE_BOOTS));
			if (held.get()) out.add(new ItemStack(Items.NETHERITE_SWORD));
			return out;
		}
		for (EquipmentSlot s : SLOTS) {
			ItemStack st = p.getItemBySlot(s);
			if (!st.isEmpty()) out.add(st);
		}
		if (held.get() && !p.getMainHandItem().isEmpty()) out.add(p.getMainHandItem());
		return out;
	}

	private boolean isEmpty(LocalPlayer p) {
		for (EquipmentSlot s : SLOTS) if (!p.getItemBySlot(s).isEmpty()) return false;
		return true;
	}

	@Override public boolean visible() { return !items(false).isEmpty(); }
	@Override public int width() { return durability.get() ? 58 : 24; }
	@Override public int height() { return Math.max(1, items(true).size()) * 18 + 4; }

	@Override public void render(GuiGraphics g, boolean editing) {
		List<ItemStack> list = items(editing);
		Font f = Minecraft.getInstance().font;
		int h = list.size() * 18 + 4;
		if (background.get()) Theme.rect(g, 0, 0, width(), h, HudTheme.bg(), HudTheme.radius());
		int y = 2;
		for (ItemStack st : list) {
			g.renderItem(st, 3, y);
			if (durability.get() && st.isDamageableItem()) {
				int left = st.getMaxDamage() - st.getDamageValue();
				float frac = (float) left / st.getMaxDamage();
				int col = frac > 0.5f ? Theme.TEXT : frac > 0.2f ? Theme.GOLD : Theme.BLAZE;
				g.drawString(f, String.valueOf(left), 23, y + 4, col, true);
			} else if (durability.get() && st.getCount() > 1) {
				g.drawString(f, "x" + st.getCount(), 23, y + 4, Theme.TEXT, true);
			}
			y += 18;
		}
	}
}
