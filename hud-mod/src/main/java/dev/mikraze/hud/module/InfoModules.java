package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.setting.ChoiceSetting;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.LightLayer;

/** More text HUD modules, Lunar/Dawn style. */
public final class InfoModules {
	private InfoModules() {}

	static String pretty(String id) {
		StringBuilder b = new StringBuilder();
		for (String w : id.split("_")) {
			if (w.isEmpty()) continue;
			if (b.length() > 0) b.append(' ');
			b.append(Character.toUpperCase(w.charAt(0))).append(w.substring(1));
		}
		return b.toString();
	}

	/** Horizontal speed in blocks per second. */
	public static class Speed extends TextHud {
		private final BoolSetting vertical = add(new BoolSetting("vertical", "Count falling/jumping", false));
		private double lastX, lastY, lastZ, bps;
		private boolean has;
		public Speed() { super("speed", "Speed", "How fast you move, in blocks per second", false, 0.005, 0.24); }
		@Override public String keywords() { return "bps velocity"; }
		@Override public void tick() {
			LocalPlayer p = Minecraft.getInstance().player;
			if (p == null) { has = false; return; }
			if (has) {
				double dx = p.getX() - lastX, dy = p.getY() - lastY, dz = p.getZ() - lastZ;
				double d = Math.sqrt(dx * dx + dz * dz + (vertical.get() ? dy * dy : 0)) * 20;
				bps = bps * 0.6 + d * 0.4;
			}
			lastX = p.getX(); lastY = p.getY(); lastZ = p.getZ(); has = true;
		}
		@Override protected List<Line> lines(boolean editing) {
			return List.of(new Line("BPS", String.format("%.2f", Minecraft.getInstance().player == null ? 5.61 : bps)));
		}
	}

	/** The biome you're standing in. */
	public static class Biome extends TextHud {
		public Biome() { super("biome", "Biome", "The biome you're standing in", false, 0.995, 0.17); }
		@Override protected List<Line> lines(boolean editing) {
			Minecraft mc = Minecraft.getInstance();
			if (mc.player == null || mc.level == null) return List.of(new Line("BIOME", "Plains"));
			String name = mc.level.getBiome(mc.player.blockPosition()).unwrapKey()
				.map(k -> pretty(k.identifier().getPath())).orElse("Unknown");
			return List.of(new Line("BIOME", name));
		}
	}

	/** Day number and the in-game time. */
	public static class DayCounter extends TextHud {
		private final BoolSetting time = add(new BoolSetting("time", "In-game time", true));
		public DayCounter() { super("day", "Day Counter", "Which Minecraft day it is, plus the in-game time", false, 0.995, 0.24); }
		@Override public String keywords() { return "time days"; }
		@Override protected List<Line> lines(boolean editing) {
			long t = Minecraft.getInstance().level == null ? 30000 : TimeChanger.realDayTime();
			List<Line> out = new ArrayList<>();
			out.add(new Line("DAY", String.valueOf(t / 24000L + 1)));
			if (time.get()) {
				long d = Math.floorMod(t + 6000, 24000);
				out.add(new Line("TIME", String.format("%02d:%02d", d / 1000, d % 1000 * 60 / 1000)));
			}
			return out;
		}
	}

	/** The server address you're on. */
	public static class ServerAddress extends TextHud {
		public ServerAddress() { super("server", "Server Address", "Which server you're playing on", false, 0.5, 0.09); }
		@Override public String keywords() { return "ip"; }
		@Override protected List<Line> lines(boolean editing) {
			Minecraft mc = Minecraft.getInstance();
			if (mc.getCurrentServer() != null) return List.of(new Line("IP", mc.getCurrentServer().ip));
			return List.of(new Line("IP", mc.getSingleplayerServer() != null ? "Singleplayer" : "play.example.net"));
		}
	}

	/** Java memory use. */
	public static class Memory extends TextHud {
		private final ChoiceSetting mode = add(new ChoiceSetting("mode", "Show", "Percent", List.of("Percent", "MB", "Both")));
		public Memory() { super("memory", "Memory", "How much RAM the game is using", false, 0.995, 0.32); }
		@Override public String keywords() { return "ram"; }
		@Override protected List<Line> lines(boolean editing) {
			Runtime r = Runtime.getRuntime();
			long used = (r.totalMemory() - r.freeMemory()) >> 20, max = r.maxMemory() >> 20;
			int pct = (int) (used * 100 / Math.max(1, max));
			String v = switch (mode.get()) {
				case "MB" -> used + " / " + max + " MB";
				case "Both" -> pct + "% · " + used + " MB";
				default -> pct + "%";
			};
			return List.of(new Line("MEM", v));
		}
	}

	/** How long you've been in this world/server. */
	public static class SessionTime extends TextHud {
		private long start;
		private Object world;
		public SessionTime() { super("session", "Session Time", "How long you've been playing this session", false, 0.995, 0.39); }
		@Override public String keywords() { return "timer playtime"; }
		@Override public void tick() {
			Object w = Minecraft.getInstance().level;
			if (w != world) { world = w; start = System.currentTimeMillis(); }
		}
		@Override protected List<Line> lines(boolean editing) {
			long s = start == 0 ? 754 : (System.currentTimeMillis() - start) / 1000;
			String v = s >= 3600 ? String.format("%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60) : String.format("%d:%02d", s / 60, s % 60);
			return List.of(new Line("TIME", v));
		}
	}

	/** Light level where you stand (handy for mob-proofing). */
	public static class LightLevel extends TextHud {
		public LightLevel() { super("light", "Light Level", "Block light where you stand (below 1 = mobs can spawn)", false, 0.995, 0.46); }
		@Override protected List<Line> lines(boolean editing) {
			Minecraft mc = Minecraft.getInstance();
			if (mc.player == null || mc.level == null) return List.of(new Line("LIGHT", "12"));
			BlockPos pos = mc.player.blockPosition();
			int block = mc.level.getBrightness(LightLayer.BLOCK, pos), sky = mc.level.getBrightness(LightLayer.SKY, pos);
			return List.of(new Line("LIGHT", block + "  (sky " + sky + ")"));
		}
	}

	/** Hunger and the hidden saturation value. */
	public static class Saturation extends TextHud {
		public Saturation() { super("saturation", "Saturation", "Shows your hunger and hidden saturation", false, 0.5, 0.80); }
		@Override public String keywords() { return "food hunger"; }
		@Override protected List<Line> lines(boolean editing) {
			LocalPlayer p = Minecraft.getInstance().player;
			if (p == null) return List.of(new Line("FOOD", "18"), new Line("SAT", "5.2"));
			var f = p.getFoodData();
			return List.of(new Line("FOOD", String.valueOf(f.getFoodLevel())), new Line("SAT", String.format("%.1f", f.getSaturationLevel())));
		}
	}

	/** Hits in a row without being hit back. */
	public static class Combo extends TextHud {
		public Combo() { super("combo", "Combo Counter", "Hits in a row without getting hit back", Category.COMBAT, false, 0.40, 0.60); }
		@Override public boolean visible() { return CombatTracker.combo() > 0; }
		@Override protected List<Line> lines(boolean editing) {
			int c = CombatTracker.combo();
			return List.of(new Line("COMBO", String.valueOf(c == 0 && editing ? 3 : c)));
		}
	}

	/** Distance of your last hit. */
	public static class Reach extends TextHud {
		public Reach() { super("reach", "Reach Display", "How far away your last hit was", Category.COMBAT, false, 0.60, 0.60); }
		@Override public boolean visible() { return CombatTracker.lastReach() >= 0 && CombatTracker.sinceHit() < 4000; }
		@Override protected List<Line> lines(boolean editing) {
			double r = CombatTracker.lastReach();
			return List.of(new Line("REACH", String.format("%.2f", r < 0 ? 2.87 : r)));
		}
	}
}
