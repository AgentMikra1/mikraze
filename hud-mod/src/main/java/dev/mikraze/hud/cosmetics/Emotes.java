package dev.mikraze.hud.cosmetics;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.minecraft.client.CameraType;
import net.minecraft.client.Minecraft;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.core.particles.ParticleTypes;
import net.minecraft.world.entity.player.Player;

/** Emotes: whole-body animations that every Mikraze player nearby sees. */
public final class Emotes {
	private Emotes() {}

	/** Target rotations for one moment of an emote. NaN = leave that angle to vanilla. */
	public static final class Frame {
		final float[] r = new float[18]; // head, body, rightArm, leftArm, rightLeg, leftLeg × (x, y, z)
		/** Whole body: turn (degrees), lift (blocks, negative = down), lean forward (degrees). */
		public float spin, lift, lean;
		/** 0..1: fades the emote in and out. */
		public float blend = 1;
		Frame() { java.util.Arrays.fill(r, Float.NaN); }
		Frame head(float x, float y, float z) { return set(0, x, y, z); }
		Frame body(float x, float y, float z) { return set(3, x, y, z); }
		Frame rArm(float x, float y, float z) { return set(6, x, y, z); }
		Frame lArm(float x, float y, float z) { return set(9, x, y, z); }
		Frame rLeg(float x, float y, float z) { return set(12, x, y, z); }
		Frame lLeg(float x, float y, float z) { return set(15, x, y, z); }
		private Frame set(int i, float x, float y, float z) { r[i] = x; r[i + 1] = y; r[i + 2] = z; return this; }
	}

	interface Anim { void at(Frame f, float t); }

	/** seconds <= 0: loops until you move. */
	public record Emote(String id, String name, float seconds, Anim anim, String icon) {}

	private record Active(String id, long start) {}

	public static final Map<String, Emote> ALL = new LinkedHashMap<>();
	private static final Map<UUID, Active> ACTIVE = new ConcurrentHashMap<>();

	private static final float PI = (float) Math.PI;
	private static float s(float t, float hz) { return (float) Math.sin(t * hz * 2 * Math.PI); }
	private static float c(float t, float hz) { return (float) Math.cos(t * hz * 2 * Math.PI); }

	private static void add(String id, String name, float sec, String icon, Anim a) { ALL.put(id, new Emote(id, name, sec, a, icon)); }

	static {
		add("wave", "Wave", 2.6f, "wave", (f, t) -> f.rArm(0, 0, 2.5f + 0.35f * s(t, 2.2f)).head(0, 0, 0.08f * s(t, 1.1f)));
		add("dance", "Disco", 0, "dance", (f, t) -> {
			boolean up = ((int) (t * 2)) % 2 == 0;
			f.rArm(up ? -0.2f : -0.7f, up ? 0 : 0.6f, up ? 2.4f : -0.3f).lArm(-0.3f, 0, -0.7f)
				.rLeg(0.35f * s(t, 2), 0, 0).lLeg(-0.35f * s(t, 2), 0, 0).head(0.15f * s(t, 4), 0.2f * s(t, 1), 0);
			f.lift = 0.07f * Math.abs(s(t, 2));
		});
		add("clap", "Clap", 0, "clap", (f, t) -> {
			float k = 0.5f + 0.5f * s(t, 3);
			f.rArm(-1.3f, -0.15f - 0.45f * k, 0).lArm(-1.3f, 0.15f + 0.45f * k, 0).head(0.1f, 0, 0);
		});
		add("dab", "Dab", 2.2f, "dab", (f, t) -> f.head(0.65f, -0.55f, 0).rArm(-1.6f, -0.95f, 0).lArm(0, 0, -2.3f));
		add("cheer", "Cheer", 3.0f, "cheer", (f, t) -> {
			f.rArm(0, 0, 2.7f + 0.2f * s(t, 3)).lArm(0, 0, -2.7f - 0.2f * s(t, 3)).head(-0.3f, 0, 0);
			f.lift = 0.25f * Math.max(0, s(t, 1.5f));
		});
		add("floss", "Floss", 0, "floss", (f, t) -> {
			float side = s(t, 2.4f);
			float front = Math.signum(c(t, 2.4f));
			f.rArm(0.35f * front, 0, 0.55f * side).lArm(-0.35f * front, 0, 0.55f * side).body(0, -0.25f * side, 0)
				.rLeg(0, 0, -0.1f * side).lLeg(0, 0, -0.1f * side).head(0, 0.25f * side, 0);
		});
		add("heart", "Heart", 3.2f, "heart", (f, t) -> f.rArm(-2.35f, -0.5f, -0.15f).lArm(-2.35f, 0.5f, 0.15f).head(-0.2f, 0, 0.1f * s(t, 0.8f)));
		add("sit", "Sit", 0, "sit", (f, t) -> {
			f.rLeg(-1.45f, 0.15f, 0).lLeg(-1.45f, -0.15f, 0).rArm(-0.45f, 0, 0.05f).lArm(-0.45f, 0, -0.05f).head(0.1f * s(t, 0.25f), 0, 0);
			f.lift = -0.62f;
		});
		add("bow", "Bow", 2.2f, "bow", (f, t) -> {
			float k = Math.min(1, Math.min(t * 3, (2.2f - t) * 3));
			f.rArm(0.25f * k, 0, 0).lArm(0.25f * k, 0, 0).head(0.4f * k, 0, 0);
			f.lean = 35 * k;
		});
		add("salute", "Salute", 2.4f, "salute", (f, t) -> f.rArm(-2.2f, -0.7f, 0.25f).head(-0.1f, 0, 0));
		add("facepalm", "Facepalm", 2.6f, "facepalm", (f, t) -> f.rArm(-2.05f, -0.55f, 0).head(0.45f, 0.18f * s(t, 1.2f), 0));
		add("tpose", "T-Pose", 0, "tpose", (f, t) -> f.rArm(0, 0, PI / 2).lArm(0, 0, -PI / 2).head(0, 0, 0).rLeg(0, 0, 0).lLeg(0, 0, 0));
		add("spin", "Spin", 0, "spin", (f, t) -> {
			f.rArm(0, 0, 1.3f).lArm(0, 0, -1.3f).head(-0.2f, 0, 0);
			f.spin = t * 540;
		});
		add("zombie", "Zombie", 0, "zombie", (f, t) -> f.rArm(-1.5f + 0.1f * s(t, 0.7f), 0.05f, 0).lArm(-1.5f - 0.1f * s(t, 0.7f), -0.05f, 0)
			.head(0.15f, 0, 0.25f * s(t, 0.4f)).rLeg(0.25f * s(t, 0.8f), 0, 0).lLeg(-0.25f * s(t, 0.8f), 0, 0));
		add("headbang", "Headbang", 0, "headbang", (f, t) -> f.head(0.35f + 0.35f * s(t, 3.2f), 0, 0)
			.rArm(-0.2f, 0, 2.6f).lArm(-0.6f, 0.4f, -0.5f + 0.2f * s(t, 3.2f)));
		add("shrug", "Shrug", 1.8f, "shrug", (f, t) -> {
			float k = Math.min(1, Math.min(t * 4, (1.8f - t) * 4));
			f.rArm(-0.5f * k, 0.6f * k, 0.5f * k).lArm(-0.5f * k, -0.6f * k, -0.5f * k).head(0, 0, 0.22f * k);
		});
	}

	public static Emote get(String id) { return id == null ? null : ALL.get(id); }
	public static List<Emote> list() { return new ArrayList<>(ALL.values()); }

	public static void play(UUID who, String id) {
		if (who == null || get(id) == null) return;
		ACTIVE.put(who, new Active(id, System.currentTimeMillis()));
	}

	public static void stop(UUID who) { if (who != null) ACTIVE.remove(who); }

	public static String playing(UUID who) {
		Active a = who == null ? null : ACTIVE.get(who);
		return a == null ? null : a.id();
	}

	// ------------------------------------------------------------ your own emotes

	private static CameraType cameraBefore;
	private static double startX, startZ;

	/** Plays an emote on you and tells the other Mikraze players on this server. */
	public static void playSelf(String id) {
		Minecraft mc = Minecraft.getInstance();
		UUID me = Wardrobe.self();
		if (me == null || get(id) == null) return;
		play(me, id);
		CosmeticsNet.send("{\"t\":\"emote\",\"id\":\"" + id + "\"}");
		if (mc.player != null) { startX = mc.player.getX(); startZ = mc.player.getZ(); }
		if (cameraBefore == null && mc.options.getCameraType() == CameraType.FIRST_PERSON && dev.mikraze.hud.module.Modules.COSMETICS.emoteCamera.get()) {
			cameraBefore = CameraType.FIRST_PERSON;
			mc.options.setCameraType(CameraType.THIRD_PERSON_FRONT);
		}
	}

	public static void stopSelf() {
		UUID me = Wardrobe.self();
		if (me != null && ACTIVE.remove(me) != null) CosmeticsNet.send("{\"t\":\"stop\"}");
		if (cameraBefore != null) {
			Minecraft.getInstance().options.setCameraType(cameraBefore);
			cameraBefore = null;
		}
	}

	public static void register() {
		ClientTickEvents.END_CLIENT_TICK.register(Emotes::tick);
	}

	private static void tick(Minecraft mc) {
		long now = System.currentTimeMillis();
		UUID me = Wardrobe.self();
		for (var e : ACTIVE.entrySet()) {
			Emote em = get(e.getValue().id());
			float t = (now - e.getValue().start()) / 1000f;
			boolean done = em == null || (em.seconds() > 0 ? t > em.seconds() : t > 90);
			if (!done && mc.level != null && !e.getKey().equals(me)) {
				Player p = mc.level.getPlayerByUUID(e.getKey());
				// Someone else started walking: their emote is over.
				if (p != null && t > 0.4f && p.getDeltaMovement().horizontalDistanceSqr() > 0.004) done = true;
				if (p != null && em != null && em.id().equals("heart") && mc.level.random.nextInt(8) == 0)
					mc.level.addParticle(ParticleTypes.HEART, p.getX(), p.getY() + 2.3, p.getZ(), 0, 0.05, 0);
			}
			if (done) {
				if (e.getKey().equals(me)) stopSelf();
				else ACTIVE.remove(e.getKey());
			}
		}
		if (me != null && ACTIVE.containsKey(me)) {
			var p = mc.player;
			boolean moved = p != null && (p.input.hasForwardImpulse() || p.input.getMoveVector().lengthSquared() > 0.01f
				|| p.input.keyPresses.jump() || p.input.keyPresses.shift()
				|| Math.abs(p.getX() - startX) + Math.abs(p.getZ() - startZ) > 0.6);
			if (moved || mc.options.keyAttack.isDown() || mc.options.keyUse.isDown()) stopSelf();
			else if (p != null && "heart".equals(playing(me)) && p.level().random.nextInt(8) == 0)
				p.level().addParticle(ParticleTypes.HEART, p.getX(), p.getY() + 2.3, p.getZ(), 0, 0.05, 0);
		} else if (cameraBefore != null) {
			stopSelf();
		}
	}

	// ------------------------------------------------------------ applying to the model

	/** How far into the emote (0..1 blend) and the frame for this player right now, or null. */
	public static Frame frame(UUID who) {
		Active a = who == null ? null : ACTIVE.get(who);
		if (a == null) return null;
		Emote em = get(a.id());
		if (em == null) return null;
		float t = (System.currentTimeMillis() - a.start()) / 1000f;
		Frame f = new Frame();
		em.anim().at(f, t);
		float blend = Math.min(1, t / 0.18f);
		if (em.seconds() > 0) blend = Math.min(blend, Math.max(0, (em.seconds() - t) / 0.18f));
		f.blend = blend;
		return f;
	}

	public static void apply(PlayerModel m, Frame f) {
		ModelPart[] parts = {m.head, m.body, m.rightArm, m.leftArm, m.rightLeg, m.leftLeg};
		for (int i = 0; i < parts.length; i++) {
			ModelPart p = parts[i];
			p.xRot = mix(p.xRot, f.r[i * 3], f.blend);
			p.yRot = mix(p.yRot, f.r[i * 3 + 1], f.blend);
			p.zRot = mix(p.zRot, f.r[i * 3 + 2], f.blend);
		}
		// Emotes are done standing up straight.
		if (f.blend > 0) {
			m.body.xRot = mix(m.body.xRot, Float.isNaN(f.r[3]) ? 0 : f.r[3], f.blend);
		}
	}

	private static float mix(float vanilla, float target, float k) {
		return Float.isNaN(target) ? vanilla : vanilla + (target - vanilla) * k;
	}
}
