package dev.mikraze.hud.module;

import dev.mikraze.hud.MikrazeHud;
import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.setting.ChoiceSetting;
import java.util.List;
import net.minecraft.client.CameraType;
import net.minecraft.client.Minecraft;

/** Hold your freelook key (Left Alt) to look around your player without turning. */
public class Freelook extends Module {
	public final ChoiceSetting mode = add(new ChoiceSetting("mode", "Key", "Hold", List.of("Hold", "Toggle")));
	public final BoolSetting front = add(new BoolSetting("front", "Camera in front of you", false));

	public boolean active;
	public float yaw, pitch;
	private CameraType saved;
	private boolean wasDown;

	public Freelook() { super("freelook", "Freelook", "Hold Left Alt to look around without turning (360° view)", Category.GAMEPLAY, true); }

	@Override public String keywords() { return "perspective 360 camera"; }

	@Override public void tick() {
		Minecraft mc = Minecraft.getInstance();
		boolean down = MikrazeHud.FREELOOK_KEY.isDown();
		boolean want = mode.get().equals("Toggle") ? (down && !wasDown ? !active : active) : down;
		wasDown = down;
		if (mc.player == null || mc.screen != null && !active) want = false;
		if (want && !active) start(mc);
		else if (!want && active) stop(mc);
	}

	private void start(Minecraft mc) {
		active = true;
		yaw = mc.player.getYRot();
		pitch = mc.player.getXRot();
		saved = mc.options.getCameraType();
		mc.options.setCameraType(front.get() ? CameraType.THIRD_PERSON_FRONT : CameraType.THIRD_PERSON_BACK);
	}

	public void stop(Minecraft mc) {
		active = false;
		if (saved != null) mc.options.setCameraType(saved);
		saved = null;
	}

	@Override public void toggle() {
		if (enabled && active) stop(Minecraft.getInstance());
		super.toggle();
	}

	/** Mouse movement goes to the camera instead of the player (same sensitivity as vanilla). */
	public void turn(double dx, double dy) {
		yaw += (float) dx * 0.15f;
		pitch = Math.max(-90f, Math.min(90f, pitch + (float) dy * 0.15f));
	}
}
