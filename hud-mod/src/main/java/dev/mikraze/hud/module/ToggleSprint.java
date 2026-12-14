package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import java.util.List;
import net.minecraft.client.Minecraft;

/** Tap your sprint key once to keep sprinting. */
public class ToggleSprint extends TextHud {
	private final BoolSetting showText = add(new BoolSetting("text", "Show status text", true));
	public boolean toggled;
	private boolean wasDown;

	public ToggleSprint() {
		super("togglesprint", "Toggle Sprint", "Tap sprint once to keep sprinting", Category.GAMEPLAY, false, 0.005, 0.95);
	}

	@Override public void tick() {
		Minecraft mc = Minecraft.getInstance();
		if (mc.player == null) return;
		boolean physical = com.mojang.blaze3d.platform.InputConstants.isKeyDown(mc.getWindow(),
			net.fabricmc.fabric.api.client.keybinding.v1.KeyBindingHelper.getBoundKeyOf(mc.options.keySprint).getValue());
		if (physical && !wasDown && mc.screen == null) toggled = !toggled;
		wasDown = physical;
		if (toggled) mc.options.keySprint.setDown(true);
	}

	@Override public boolean visible() { return showText.get() && toggled; }

	@Override protected List<Line> lines(boolean editing) {
		return List.of(new Line("", "[Sprinting (Toggled)]"));
	}
}
