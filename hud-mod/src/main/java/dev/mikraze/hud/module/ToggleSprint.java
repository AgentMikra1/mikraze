package dev.mikraze.hud.module;

import com.mojang.blaze3d.platform.InputConstants;
import dev.mikraze.hud.setting.BoolSetting;
import java.util.ArrayList;
import java.util.List;
import net.fabricmc.fabric.api.client.keybinding.v1.KeyBindingHelper;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;

/** Tap your sprint key once to keep sprinting (and optionally the same for sneak). */
public class ToggleSprint extends TextHud {
	private final BoolSetting showText = add(new BoolSetting("text", "Show status text", true));
	private final BoolSetting sneak = add(new BoolSetting("sneak", "Toggle sneak too", false));
	public boolean toggled, sneaking;
	private boolean wasDown, wasSneakDown;

	public ToggleSprint() {
		super("togglesprint", "Toggle Sprint", "Tap sprint once to keep sprinting (sneak too, if you like)", Category.GAMEPLAY, false, 0.005, 0.95);
	}

	@Override public String keywords() { return "toggle sneak crouch"; }

	static boolean physical(Minecraft mc, KeyMapping km) {
		InputConstants.Key k = KeyBindingHelper.getBoundKeyOf(km);
		if (k.getType() != InputConstants.Type.KEYSYM || k.getValue() < 0) return km.isDown();
		return InputConstants.isKeyDown(mc.getWindow(), k.getValue());
	}

	/** Runs before the game reads the keys, so there's no one-tick flicker when you let go. */
	@Override public void preTick() {
		Minecraft mc = Minecraft.getInstance();
		if (mc.player == null) return;
		boolean down = physical(mc, mc.options.keySprint);
		if (down && !wasDown && mc.screen == null) toggled = !toggled;
		wasDown = down;
		if (toggled) mc.options.keySprint.setDown(true);

		if (sneak.get()) {
			boolean sd = physical(mc, mc.options.keyShift);
			if (sd && !wasSneakDown && mc.screen == null) sneaking = !sneaking;
			wasSneakDown = sd;
			if (sneaking) mc.options.keyShift.setDown(true);
			else if (!sd) mc.options.keyShift.setDown(false);
		} else if (sneaking) {
			sneaking = false;
			mc.options.keyShift.setDown(false);
		}
	}

	@Override public void toggle() {
		super.toggle();
		if (!enabled) {
			Minecraft mc = Minecraft.getInstance();
			if (toggled) mc.options.keySprint.setDown(false);
			if (sneaking) mc.options.keyShift.setDown(false);
			toggled = sneaking = false;
		}
	}

	@Override public boolean visible() { return showText.get() && (toggled || sneaking); }

	@Override protected List<Line> lines(boolean editing) {
		List<Line> out = new ArrayList<>();
		if (sneaking) out.add(new Line("", "[Sneaking (Toggled)]"));
		if (toggled || out.isEmpty()) out.add(new Line("", "[Sprinting (Toggled)]"));
		return out;
	}
}
