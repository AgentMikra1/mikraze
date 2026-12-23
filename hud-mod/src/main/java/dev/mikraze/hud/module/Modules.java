package dev.mikraze.hud.module;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** Every module, in menu order. Static so mixins can reach them cheaply. */
public final class Modules {
	private Modules() {}

	// HUD
	public static final HudTheme HUD_THEME = new HudTheme();
	public static final HudModules.Fps FPS = new HudModules.Fps();
	public static final HudModules.Cps CPS = new HudModules.Cps();
	public static final Keystrokes KEYSTROKES = new Keystrokes();
	public static final ArmorStatus ARMOR = new ArmorStatus();
	public static final PotionEffects POTIONS = new PotionEffects();
	public static final HudModules.Coords COORDS = new HudModules.Coords();
	public static final Compass COMPASS = new Compass();
	public static final HudModules.Ping PING = new HudModules.Ping();
	public static final HudModules.Clock CLOCK = new HudModules.Clock();
	public static final InfoModules.Speed SPEED = new InfoModules.Speed();
	public static final InfoModules.Biome BIOME = new InfoModules.Biome();
	public static final InfoModules.DayCounter DAY = new InfoModules.DayCounter();
	public static final InfoModules.ServerAddress SERVER = new InfoModules.ServerAddress();
	public static final InfoModules.Memory MEMORY = new InfoModules.Memory();
	public static final InfoModules.SessionTime SESSION = new InfoModules.SessionTime();
	public static final InfoModules.LightLevel LIGHT = new InfoModules.LightLevel();
	public static final InfoModules.Saturation SATURATION = new InfoModules.Saturation();
	// Combat
	public static final InfoModules.Combo COMBO = new InfoModules.Combo();
	public static final InfoModules.Reach REACH = new InfoModules.Reach();
	public static final Cooldowns COOLDOWNS = new Cooldowns();
	public static final ItemCounter ITEM_COUNTER = new ItemCounter();
	public static final WorldModules.HideTotem HIDE_TOTEM = new WorldModules.HideTotem();
	// Visual
	public static final Crosshair CROSSHAIR = new Crosshair();
	public static final VisualModules.Fullbright FULLBRIGHT = new VisualModules.Fullbright();
	public static final VisualModules.LowFire LOW_FIRE = new VisualModules.LowFire();
	public static final WorldModules.LowShield LOW_SHIELD = new WorldModules.LowShield();
	public static final VisualModules.NoHurtCam NO_HURT_CAM = new VisualModules.NoHurtCam();
	public static final WorldModules.CleanOverlays CLEAN_OVERLAYS = new WorldModules.CleanOverlays();
	public static final WorldModules.Scoreboard SCOREBOARD = new WorldModules.Scoreboard();
	public static final TitleMenu TITLE_MENU = new TitleMenu();
	public static final CosmeticsModule COSMETICS = new CosmeticsModule();
	public static final dev.mikraze.hud.shaders.ShadersModule SHADERS = new dev.mikraze.hud.shaders.ShadersModule();
	public static final FriendsModule FRIENDS = new FriendsModule();
	// World
	public static final TimeChanger TIME_CHANGER = new TimeChanger();
	public static final WorldModules.ClearWeather CLEAR_WEATHER = new WorldModules.ClearWeather();
	// Gameplay
	public static final VisualModules.Zoom ZOOM = new VisualModules.Zoom();
	public static final Freelook FREELOOK = new Freelook();
	public static final ToggleSprint TOGGLE_SPRINT = new ToggleSprint();
	public static final WorldModules.ChatTimestamps CHAT_TIME = new WorldModules.ChatTimestamps();

	public static final List<Module> ALL = List.of(
		HUD_THEME, FPS, CPS, KEYSTROKES, ARMOR, POTIONS, COORDS, COMPASS, PING, CLOCK,
		SPEED, BIOME, DAY, SERVER, MEMORY, SESSION, LIGHT, SATURATION,
		COMBO, REACH, COOLDOWNS, ITEM_COUNTER, HIDE_TOTEM,
		CROSSHAIR, FULLBRIGHT, LOW_FIRE, LOW_SHIELD, NO_HURT_CAM, CLEAN_OVERLAYS, SCOREBOARD, TITLE_MENU, COSMETICS, SHADERS, FRIENDS,
		TIME_CHANGER, CLEAR_WEATHER,
		ZOOM, FREELOOK, TOGGLE_SPRINT, CHAT_TIME);

	public static List<Module> in(Category c) {
		List<Module> out = new ArrayList<>();
		for (Module m : ALL) if (m.category == c) out.add(m);
		return out;
	}

	/** Modules whose name, description or keywords contain every word of the query. */
	public static List<Module> search(String q) {
		String[] words = q.toLowerCase(Locale.ROOT).trim().split("\\s+");
		List<Module> out = new ArrayList<>();
		for (Module m : ALL) {
			String hay = (m.name + " " + m.description + " " + m.keywords() + " " + m.category.label).toLowerCase(Locale.ROOT);
			boolean all = true;
			for (String w : words) if (!w.isEmpty() && !hay.contains(w)) { all = false; break; }
			if (all) out.add(m);
		}
		return out;
	}

	public static List<HudModule> hud() {
		List<HudModule> out = new ArrayList<>();
		for (Module m : ALL) if (m instanceof HudModule h) out.add(h);
		return out;
	}
}
