package dev.mikraze.hud.cosmetics;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.renderer.SubmitNodeCollector;

/**
 * Mikra's collab auras, drawn as glowing blocks around the player (not particles), so they look
 * the same for everyone and loop cleanly. Model space: y points down, the feet are at y = 24.
 */
final class MikraAuras {
	private MikraAuras() {}

	private static final int[] FIRE = {0xFFFFF0B8, 0xFFFFC23D, 0xFFFF8A1F, 0xFFFF5A12, 0xFFE8280C, 0xFFB01806, 0xFF6A0A02};

	private static float sin(double x) { return (float) Math.sin(x); }
	private static float cos(double x) { return (float) Math.cos(x); }
	private static int a(int argb, float alpha) { return (int) (255 * Math.max(0, Math.min(1, alpha))) << 24 | argb & 0xFFFFFF; }
	/** Same numbers every frame for the same i, different for different i. */
	private static float hash(int i) { int h = i * 0x9E3779B1; h ^= h >>> 15; h *= 0x85EBCA6B; h ^= h >>> 13; return (h & 0xFFFF) / 65535f; }

	static void draw(String id, PoseStack ps, SubmitNodeCollector n, float t) {
		switch (id) {
			case "mikra_firering" -> fireRing(ps, n, t);
			case "mikra_vortex" -> vortex(ps, n, t);
			default -> {}
		}
	}

	/** A ring of fire around your feet: flames lick up, flicker and lean as the ring turns. */
	private static void fireRing(PoseStack ps, SubmitNodeCollector n, float t) {
		Voxel.submit(ps, n, Voxel.glow(), Voxel.FULL_BRIGHT, e -> {
			int count = 44;
			float r = 12.5f, turn = t * 0.9f;
			for (int k = 0; k < count; k++) {
				double ang = k * Math.PI * 2 / count + turn;
				float bx = cos(ang) * r, bz = sin(ang) * r;
				// each flame breathes at its own pace
				float h = 0.55f + 0.45f * sin(t * (5.0 + 2.0 * hash(k)) + k * 1.7f) * sin(t * 2.3f + k * 0.9f);
				int steps = 7;
				for (int s = 0; s < steps; s++) {
					float f = s / (float) (steps - 1);
					float lean = f * f * 2.2f;            // tips trail behind the turning ring
					float sway = sin(t * 9 + k * 2.1f + s * 0.8f) * 0.45f * f;
					float x = bx - sin(ang) * lean + cos(ang) * sway, z = bz + cos(ang) * lean + sin(ang) * sway;
					float y = 24 - 0.3f - s * 1.35f * (0.55f + h);
					float size = 1.6f * (1 - f * 0.78f);
					int c = FIRE[Math.min(FIRE.length - 1, (int) (f * 4.2f + (1 - h) * 1.6f))];
					e.cube(x, y, z, size, a(c, (1 - f * 0.55f) * (0.55f + 0.45f * h)));
				}
				// glowing embers in the ground ring
				e.cube(bx, 24 - 0.15f, bz, 1.1f, a(0xFF5A12, 0.9f));
			}
			// soft heat glow on the floor
			for (int i = 1; i <= 3; i++) {
				float g = r + 1.5f + i * 1.2f;
				e.box(-g, 24 - 0.05f, -g, g, 24 - 0.02f, g, a(0xFF4A12, 0.07f / i));
			}
		});
	}

	/** Embers spiral up around you from your feet to above your head, fading at the top. */
	private static void vortex(PoseStack ps, SubmitNodeCollector n, float t) {
		Voxel.submit(ps, n, Voxel.glow(), Voxel.FULL_BRIGHT, e -> {
			int count = 70;
			for (int k = 0; k < count; k++) {
				float ph = hash(k), speed = 0.28f + 0.12f * hash(k + 999);
				float p = (t * speed + ph) % 1f;
				double ang = (p * 1.6 + k * 0.13) * Math.PI * 2;
				float rad = 14.5f - 6.5f * p, y = 25 - 38 * p;
				float x = cos(ang) * rad, z = sin(ang) * rad;
				float life = sin(Math.PI * p);
				int c = k % 3 == 0 ? 0xFFFFF0C8 : k % 3 == 1 ? 0xFFFFC23D : 0xFFFF8A1F;
				float s = 0.55f + 0.75f * life;
				e.cube(x, y, z, s, a(c, life));
				// a short tail behind each ember
				double back = ang - 0.18;
				e.cube(cos(back) * (rad + 0.3f), y + 0.9f, sin(back) * (rad + 0.3f), s * 0.6f, a(0xFF5A12, life * 0.5f));
			}
		});
	}
}
