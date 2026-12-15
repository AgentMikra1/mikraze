package dev.mikraze.hud.cosmetics;

import dev.mikraze.hud.module.Modules;
import java.awt.Color;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.minecraft.client.CameraType;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.core.particles.DustParticleOptions;
import net.minecraft.core.particles.ParticleOptions;
import net.minecraft.core.particles.ParticleTypes;
import net.minecraft.util.RandomSource;

/** Auras and trails: particles around (and behind) Mikraze players. Only your game spawns them. */
public final class Effects {
	private Effects() {}
	private static int tick;

	public static void register() {
		ClientTickEvents.END_CLIENT_TICK.register(Effects::tick);
	}

	private static void tick(Minecraft mc) {
		if (mc.level == null || mc.isPaused() || !Modules.COSMETICS.enabled || !Modules.COSMETICS.particles.get()) return;
		tick++;
		for (AbstractClientPlayer p : mc.level.players()) {
			if (p.isInvisible() || p.isSpectator() || mc.player != null && p.distanceToSqr(mc.player) > 48 * 48) continue;
			boolean me = p == mc.player;
			Catalog.Item aura = Wardrobe.item(p.getUUID(), Slot.AURA);
			Catalog.Item trail = Wardrobe.item(p.getUUID(), Slot.TRAIL);
			// Your own aura would fill your screen in first person.
			if (aura != null && !(me && mc.options.getCameraType() == CameraType.FIRST_PERSON)) aura(mc, p, aura.id());
			if (trail != null && p.getDeltaMovement().horizontalDistanceSqr() > 0.002 && p.onGround() || trail != null && p.isFallFlying()) trail(mc, p, trail.id());
		}
	}

	private static void aura(Minecraft mc, AbstractClientPlayer p, String id) {
		RandomSource r = mc.level.random;
		double x = p.getX(), y = p.getY(), z = p.getZ();
		switch (id) {
			case "flames" -> {
				if (tick % 2 != 0) return;
				double a = tick * 0.35;
				for (int i = 0; i < 2; i++) {
					double b = a + i * Math.PI;
					add(mc, ParticleTypes.FLAME, x + Math.cos(b) * 0.75, y + 0.1, z + Math.sin(b) * 0.75, 0, 0.02, 0);
				}
			}
			case "hearts" -> { if (r.nextInt(12) == 0) add(mc, ParticleTypes.HEART, x + r.nextGaussian() * 0.5, y + 2.1 + r.nextDouble() * 0.3, z + r.nextGaussian() * 0.5, 0, 0, 0); }
			case "notes" -> { if (r.nextInt(8) == 0) mc.level.addParticle(ParticleTypes.NOTE, x + r.nextGaussian() * 0.6, y + 2.2, z + r.nextGaussian() * 0.6, r.nextInt(25) / 24.0, 0, 0); }
			case "snow" -> { if (r.nextInt(2) == 0) add(mc, ParticleTypes.SNOWFLAKE, x + r.nextGaussian() * 0.6, y + 2.4, z + r.nextGaussian() * 0.6, 0, -0.03, 0); }
			case "magic" -> { if (r.nextInt(2) == 0) add(mc, ParticleTypes.ENCHANT, x + r.nextGaussian() * 0.8, y + 0.4 + r.nextDouble() * 1.6, z + r.nextGaussian() * 0.8, 0, 0.3, 0); }
			case "sparkle" -> { if (r.nextInt(5) == 0) add(mc, ParticleTypes.END_ROD, x + r.nextGaussian() * 0.6, y + 0.3 + r.nextDouble() * 1.8, z + r.nextGaussian() * 0.6, 0, 0.01, 0); }
			case "souls" -> {
				if (tick % 3 != 0) return;
				double a = -tick * 0.25;
				add(mc, ParticleTypes.SOUL_FIRE_FLAME, x + Math.cos(a) * 0.7, y + 0.2 + (tick % 40) / 25.0, z + Math.sin(a) * 0.7, 0, 0.01, 0);
			}
			case "cherry" -> { if (r.nextInt(3) == 0) add(mc, ParticleTypes.CHERRY_LEAVES, x + r.nextGaussian() * 0.7, y + 2.3, z + r.nextGaussian() * 0.7, 0, 0, 0); }
			case "electric" -> { if (r.nextInt(3) == 0) add(mc, ParticleTypes.ELECTRIC_SPARK, x + r.nextGaussian() * 0.5, y + 0.3 + r.nextDouble() * 1.7, z + r.nextGaussian() * 0.5, r.nextGaussian() * 0.05, 0, r.nextGaussian() * 0.05); }
			default -> {}
		}
	}

	private static void trail(Minecraft mc, AbstractClientPlayer p, String id) {
		RandomSource r = mc.level.random;
		double x = p.getX() - p.getDeltaMovement().x * 2, y = p.getY() + 0.1, z = p.getZ() - p.getDeltaMovement().z * 2;
		switch (id) {
			case "fire" -> add(mc, r.nextBoolean() ? ParticleTypes.FLAME : ParticleTypes.SMALL_FLAME, x + r.nextGaussian() * 0.15, y, z + r.nextGaussian() * 0.15, 0, 0.01, 0);
			case "rainbow" -> add(mc, new DustParticleOptions(Color.HSBtoRGB((tick % 60) / 60f, 0.8f, 1f) & 0xFFFFFF, 1.2f), x, y + 0.1, z, 0, 0, 0);
			case "hearts" -> { if (tick % 4 == 0) add(mc, ParticleTypes.HEART, x, y + 0.3, z, 0, 0, 0); }
			case "notes" -> { if (tick % 3 == 0) mc.level.addParticle(ParticleTypes.NOTE, x, y + 0.3, z, (tick % 25) / 24.0, 0, 0); }
			case "portal" -> { for (int i = 0; i < 2; i++) add(mc, ParticleTypes.PORTAL, x, y + 0.3, z, r.nextGaussian() * 0.3, 0.2, r.nextGaussian() * 0.3); }
			case "clouds" -> { if (tick % 2 == 0) add(mc, ParticleTypes.CLOUD, x, y, z, 0, 0.01, 0); }
			case "totem" -> add(mc, ParticleTypes.TOTEM_OF_UNDYING, x, y + 0.2, z, r.nextGaussian() * 0.05, 0.1, r.nextGaussian() * 0.05);
			default -> {}
		}
	}

	private static void add(Minecraft mc, ParticleOptions o, double x, double y, double z, double dx, double dy, double dz) {
		mc.level.addParticle(o, x, y, z, dx, dy, dz);
	}
}
