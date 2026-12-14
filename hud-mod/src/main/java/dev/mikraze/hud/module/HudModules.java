package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.setting.ChoiceSetting;
import java.time.LocalTime;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.player.LocalPlayer;

/** The simple text HUD modules. */
public final class HudModules {
	private HudModules() {}

	public static class Fps extends TextHud {
		public Fps() { super("fps", "FPS", "Your frames per second", true, 0.005, 0.01); }
		@Override protected List<Line> lines(boolean editing) {
			return List.of(new Line("FPS", String.valueOf(Minecraft.getInstance().getFps())));
		}
	}

	public static class Cps extends TextHud {
		private final ChoiceSetting mode = add(new ChoiceSetting("mode", "Show", "Left | Right", List.of("Left | Right", "Left only")));
		public Cps() { super("cps", "CPS", "Clicks per second", true, 0.005, 0.085); }
		@Override protected List<Line> lines(boolean editing) {
			String v = mode.get().equals("Left only") ? String.valueOf(CpsTracker.left()) : CpsTracker.left() + " | " + CpsTracker.right();
			return List.of(new Line("CPS", v));
		}
	}

	public static class Ping extends TextHud {
		public Ping() { super("ping", "Ping", "Your connection to the server", true, 0.005, 0.16); }
		private int latency() {
			Minecraft mc = Minecraft.getInstance();
			if (mc.player == null || mc.getConnection() == null) return -1;
			PlayerInfo info = mc.getConnection().getPlayerInfo(mc.player.getUUID());
			return info == null ? -1 : info.getLatency();
		}
		@Override public boolean visible() { return Minecraft.getInstance().getCurrentServer() != null && latency() >= 0; }
		@Override protected List<Line> lines(boolean editing) {
			int l = latency();
			return List.of(new Line("PING", (l < 0 ? "42" : String.valueOf(l)) + " ms"));
		}
	}

	public static class Coords extends TextHud {
		private final BoolSetting facing = add(new BoolSetting("facing", "Show direction", true));
		public Coords() { super("coords", "Coordinates", "Where you are and which way you face", false, 0.995, 0.10); }
		@Override protected List<Line> lines(boolean editing) {
			LocalPlayer p = Minecraft.getInstance().player;
			List<Line> out = new ArrayList<>();
			if (p == null) {
				out.add(new Line("XYZ", "128 64 -256"));
				if (facing.get()) out.add(new Line("DIR", "North"));
				return out;
			}
			out.add(new Line("XYZ", String.format("%d %d %d", (int) Math.floor(p.getX()), (int) Math.floor(p.getY()), (int) Math.floor(p.getZ()))));
			if (facing.get()) {
				String d = p.getDirection().getSerializedName();
				out.add(new Line("DIR", Character.toUpperCase(d.charAt(0)) + d.substring(1)));
			}
			return out;
		}
	}

	public static class Clock extends TextHud {
		private final ChoiceSetting format = add(new ChoiceSetting("format", "Format", "24h", List.of("24h", "12h")));
		public Clock() { super("clock", "Clock", "The real-world time", false, 0.995, 0.01); }
		@Override protected List<Line> lines(boolean editing) {
			String pattern = format.get().equals("12h") ? "h:mm a" : "HH:mm";
			return List.of(new Line("", LocalTime.now().format(DateTimeFormatter.ofPattern(pattern))));
		}
	}
}
