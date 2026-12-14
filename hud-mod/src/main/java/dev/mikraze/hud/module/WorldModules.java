package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.setting.ChoiceSetting;
import dev.mikraze.hud.setting.SliderSetting;
import java.util.List;

/** Visual tweaks and world changers (used by the mixins). */
public final class WorldModules {
	private WorldModules() {}

	public static class Scoreboard extends Module {
		public final BoolSetting hide = add(new BoolSetting("hide", "Hide the sidebar", false));
		public final SliderSetting scale = add(new SliderSetting("scale", "Size", 100, 50, 150, 5, "%"));
		public Scoreboard() { super("scoreboard", "Scoreboard", "Resize or hide the server's sidebar", Category.VISUAL, false); }
		@Override public String keywords() { return "sidebar"; }
	}

	public static class LowShield extends Module {
		public final SliderSetting amount = add(new SliderSetting("amount", "Lower by", 25, 5, 60, 5, "%"));
		public LowShield() { super("lowshield", "Low Shield", "Moves your shield down so it blocks less of the screen", Category.VISUAL, false); }
	}

	public static class CleanOverlays extends Module {
		public final BoolSetting pumpkin = add(new BoolSetting("pumpkin", "No pumpkin blur", true));
		public final BoolSetting snow = add(new BoolSetting("snow", "No powder snow frost", true));
		public final BoolSetting vignette = add(new BoolSetting("vignette", "No dark vignette", false));
		public final BoolSetting portal = add(new BoolSetting("portal", "No nether portal swirl", false));
		public CleanOverlays() { super("cleanoverlays", "Clean Overlays", "Removes pumpkin blur, frost and other screen overlays", Category.VISUAL, false); }
		@Override public String keywords() { return "pumpkin blur vignette"; }
	}

	public static class HideTotem extends Module {
		public HideTotem() { super("hidetotem", "Hide Totem Pop", "No big totem animation in your face when one pops", Category.COMBAT, false); }
		@Override public String keywords() { return "totem animation"; }
	}

	public static class ClearWeather extends Module {
		public ClearWeather() { super("clearweather", "Clear Weather", "No rain or thunder on your screen (only for you)", Category.WORLD, false); }
		@Override public String keywords() { return "rain weather"; }
	}

	public static class ChatTimestamps extends Module {
		public final ChoiceSetting format = add(new ChoiceSetting("format", "Format", "24h", List.of("24h", "12h", "24h + seconds")));
		public ChatTimestamps() { super("chattime", "Chat Timestamps", "Puts the time in front of every chat message", Category.GAMEPLAY, false); }
		@Override public String keywords() { return "chat time"; }
	}
}
