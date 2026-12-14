package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.setting.SliderSetting;

/** Modules that change how the game looks or feels (used by the mixins). */
public final class VisualModules {
	private VisualModules() {}

	public static class Zoom extends Module {
		public final SliderSetting amount = add(new SliderSetting("amount", "Zoom", 4.0, 1.5, 12.0, 0.5, "x"));
		public final BoolSetting smooth = add(new BoolSetting("smooth", "Smooth zoom", true));
		public final BoolSetting scroll = add(new BoolSetting("scroll", "Scroll to adjust", true));
		/** Current zoom (1 = none), animated toward the target each frame. */
		public float current = 1f;
		public double scrollExtra = 1.0;
		private long last = System.nanoTime();

		public Zoom() { super("zoom", "Zoom", "Hold your zoom key (C) to zoom in", Category.GAMEPLAY, true); }

		public float update(boolean held) {
			long now = System.nanoTime();
			float dt = Math.min(0.1f, (now - last) / 1e9f);
			last = now;
			if (!held) scrollExtra = 1.0;
			float target = held && enabled ? (float) (amount.get() * scrollExtra) : 1f;
			current = smooth.get() ? current + (target - current) * Math.min(1f, dt * 14f) : target;
			return current;
		}
	}

	public static class Fullbright extends Module {
		public Fullbright() { super("fullbright", "Fullbright", "See clearly in the dark (no night vision needed)", Category.VISUAL, false); }
	}

	public static class LowFire extends Module {
		public final SliderSetting height = add(new SliderSetting("height", "Lower by", 35, 0, 60, 5, "%"));
		public LowFire() { super("lowfire", "Low Fire", "Moves the burning overlay down so you can see", Category.VISUAL, true); }
	}

	public static class NoHurtCam extends Module {
		public NoHurtCam() { super("nohurtcam", "No Hurt Cam", "Stops the screen shaking when you take damage", Category.VISUAL, false); }
	}
}
