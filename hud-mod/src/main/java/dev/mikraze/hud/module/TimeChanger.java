package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.ChoiceSetting;
import java.util.List;
import net.minecraft.client.Minecraft;

/** Makes it always day (or night) — only on your screen. */
public class TimeChanger extends Module {
	public final ChoiceSetting time = add(new ChoiceSetting("time", "Time", "Day", List.of("Sunrise", "Day", "Noon", "Sunset", "Night", "Midnight")));
	/** The world's real time, saved by the mixin before we change it. */
	private static long real = -1;

	public TimeChanger() { super("timechanger", "Time Changer", "Keep it day (or night) on your screen", Category.WORLD, false); }

	@Override public String keywords() { return "day night sky"; }

	public long fixed() {
		return switch (time.get()) {
			case "Sunrise" -> 23500;
			case "Noon" -> 6000;
			case "Sunset" -> 12300;
			case "Night" -> 15000;
			case "Midnight" -> 18000;
			default -> 1000;
		};
	}

	public static void setReal(long t) { real = t; }

	public static long realDayTime() {
		var lvl = Minecraft.getInstance().level;
		if (lvl == null) return 0;
		return real >= 0 && Modules.TIME_CHANGER.enabled ? real : lvl.getDayTime();
	}
}
