package dev.mikraze.hud.module;

import java.util.ArrayList;
import java.util.List;

/** Every module, in menu order. Static so mixins can reach them cheaply. */
public final class Modules {
	private Modules() {}

	public static final HudModules.Fps FPS = new HudModules.Fps();
	public static final HudModules.Cps CPS = new HudModules.Cps();
	public static final Keystrokes KEYSTROKES = new Keystrokes();
	public static final ArmorStatus ARMOR = new ArmorStatus();
	public static final PotionEffects POTIONS = new PotionEffects();
	public static final HudModules.Coords COORDS = new HudModules.Coords();
	public static final HudModules.Ping PING = new HudModules.Ping();
	public static final HudModules.Clock CLOCK = new HudModules.Clock();
	public static final VisualModules.Fullbright FULLBRIGHT = new VisualModules.Fullbright();
	public static final VisualModules.LowFire LOW_FIRE = new VisualModules.LowFire();
	public static final VisualModules.NoHurtCam NO_HURT_CAM = new VisualModules.NoHurtCam();
	public static final VisualModules.Zoom ZOOM = new VisualModules.Zoom();
	public static final ToggleSprint TOGGLE_SPRINT = new ToggleSprint();

	public static final List<Module> ALL = List.of(
		FPS, CPS, KEYSTROKES, ARMOR, POTIONS, COORDS, PING, CLOCK,
		FULLBRIGHT, LOW_FIRE, NO_HURT_CAM,
		ZOOM, TOGGLE_SPRINT);

	public static List<Module> in(Category c) {
		List<Module> out = new ArrayList<>();
		for (Module m : ALL) if (m.category == c) out.add(m);
		return out;
	}

	public static List<HudModule> hud() {
		List<HudModule> out = new ArrayList<>();
		for (Module m : ALL) if (m instanceof HudModule h) out.add(h);
		return out;
	}
}
