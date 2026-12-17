package dev.mikraze.hud.cosmetics;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.math.Axis;
import net.minecraft.client.renderer.SubmitNodeCollector;

/** Dune's Voidling: a little creature made of void, with crystal horns, a torn-space ring and sparks falling into it. */
final class VoidPet {
	private VoidPet() {}
	private static final int VOID = 0xFF12061F, VOID2 = 0xFF1D0B33, PLATE = 0xFF2E1256, CRYSTAL = 0xFF7A35E0, TIP = 0xFFD9A8FF;

	/** Dune's D in tiny blocks (with the cape's spikes), worn front and back. */
	private static final String[] D = {"####.", ".#..#", ".#..#", ".#..#", "####."};

	private static float sin(float x) { return (float) Math.sin(x); }
	private static float cos(float x) { return (float) Math.cos(x); }
	private static int a(int rgb, float alpha) { return (int) (255 * Math.max(0, Math.min(1, alpha))) << 24 | rgb & 0xFFFFFF; }

	static void draw(PoseStack ps, SubmitNodeCollector n, int light, float t) {
		float breath = 0.5f + 0.5f * sin(t * 1.57f);        // same calm pulse as the Dune cape
		ps.translate(0, -0.6f / 16, 0);
		ps.mulPose(Axis.ZP.rotation(sin(t * 1.1f) * 0.06f));

		// Body: a rounded block of darkness with armour plates
		Voxel.submit(ps, n, Voxel.solid(), light, e -> {
			e.box(-3.0f, -2.1f, -2.1f, 3.0f, 2.1f, 2.1f, VOID);
			e.box(-2.1f, -3.0f, -2.1f, 2.1f, 3.0f, 2.1f, VOID);
			e.box(-2.1f, -2.1f, -3.0f, 2.1f, 2.1f, 3.0f, VOID);
			e.box(-2.6f, -2.6f, -2.6f, 2.6f, 2.6f, 2.6f, VOID2);
			for (int s = -1; s <= 1; s += 2) {
				e.box(s * 2.75f, -1.5f, -1.5f, s * 3.2f, 0.3f, 1.5f, PLATE);
				e.box(s * 0.5f, -3.25f, -1.4f, s * 1.9f, -2.8f, 1.7f, PLATE);
				// horns: crystal steps that curl in
				e.box(s * 1.5f, -3.9f, -0.9f, s * 2.9f, -2.5f, 0.5f, PLATE);
				e.box(s * 2.3f, -5.0f, -0.7f, s * 3.4f, -3.7f, 0.3f, 0xFF4A1C96);
				e.box(s * 2.6f, -6.0f, -0.55f, s * 3.5f, -4.9f, 0.1f, CRYSTAL);
				// ears / fins at the back
				e.box(s * 2.9f, -1.9f + 0.3f * sin(t * 2.4f), 1.3f, s * 4.1f, -0.5f + 0.3f * sin(t * 2.4f), 2.0f, PLATE);
			}
			e.box(-0.45f, -3.7f, 1.0f, 0.45f, -2.8f, 2.3f, 0xFF4A1C96);
			e.box(-0.45f, -2.6f, 2.3f, 0.45f, -1.9f, 3.5f, 0xFF4A1C96);
		});

		// Eyes: look around, blink now and then (twice in a row sometimes)
		float blinkAt = t % 4.6f;
		float open = blinkAt < 0.16f || blinkAt > 0.30f && blinkAt < 0.44f ? 0.12f : 1;
		float lookX = 0.28f * sin(t * 0.8f) * (sin(t * 0.37f) > 0 ? 1 : 0.2f), lookY = 0.12f * sin(t * 0.63f);
		Voxel.submit(ps, n, Voxel.glow(), Voxel.FULL_BRIGHT, e -> {
			for (int s = -1; s <= 1; s += 2) {
				float x = s * 1.15f + lookX, y = -0.75f + lookY;
				e.box(x - 0.6f, y - 0.75f * open, -3.12f, x + 0.6f, y + 0.6f * open, -2.95f, 0xFFB566FF);
				e.box(x - 0.33f, y - 0.45f * open, -3.2f, x + 0.33f, y + 0.4f * open, -3.0f, 0xFFFBF2FF);
				if (open == 1) e.box(x + s * 0.2f, y - 1.0f, -3.1f, x + s * 0.8f, y - 0.6f, -2.95f, 0xFFB566FF); // sharp outer corner
			}
		});

		// Light: cracks, horn tips, the D, the glow around it
		Voxel.submit(ps, n, Voxel.glow(), Voxel.FULL_BRIGHT, e -> {
			float k = 0.45f + 0.55f * breath;
			for (int s = -1; s <= 1; s += 2) {
				e.box(s * 2.8f, -6.7f, -0.45f, s * 3.35f, -6.0f, -0.05f, TIP);
				e.box(s * 3.05f, 0.7f, -1.6f, s * 3.1f, 1.0f, 0.4f, a(0xB066FF, k));
				e.box(s * 3.05f, 1.0f, 0.1f, s * 3.1f, 1.9f, 0.4f, a(0xB066FF, k));
				e.box(s * 3.2f, -1.2f, -0.2f, s * 3.28f, -0.1f, 0.2f, a(0xD9A8FF, k));
			}
			for (int side = -1; side <= 1; side += 2) {
				float top = side < 0 ? 0.4f : -1.75f, q = side < 0 ? 0.32f : 0.7f, left = -2.5f * q, z = side < 0 ? -3.02f : 3.02f;
				for (int r = 0; r < D.length; r++) for (int c = 0; c < 5; c++) if (D[r].charAt(c) == '#') {
					// the back is read from behind, so it's mirrored
					float x = side < 0 ? left + c * q : -left - (c + 1) * q;
					e.box(x, top + r * q, z, x + q, top + (r + 1) * q, z + side * 0.1f, a(0xE2B8FF, 0.5f + 0.5f * breath));
				}
			}
			for (int i = 1; i <= 3; i++) {
				float g = 2.7f + i * 0.55f + 0.25f * breath;
				e.aura(g, a(0x8A35FF, (0.26f + 0.16f * breath) / i));
			}
		});

		// Wisps hanging from below, each a chain that thins out
		Voxel.submit(ps, n, Voxel.clear(), Voxel.FULL_BRIGHT, e -> {
			for (int i = 0; i < 5; i++) {
				float bx = i == 4 ? 0 : (i % 2 == 0 ? -1.5f : 1.5f), bz = i == 4 ? 0 : (i < 2 ? -1.3f : 1.3f);
				int len = i == 4 ? 9 : 6;
				for (int s = 0; s < len; s++) {
					float f = s / (float) len, sway = f * f * 1.8f;
					float size = (i == 4 ? 1.9f : 1.35f) * (1 - f * 0.85f);
					e.cube(bx + sway * sin(t * 2.6f - s * 0.75f + i), 2.9f + s * 0.72f, bz + sway * cos(t * 2.1f - s * 0.7f + i * 2), size,
						a(Voxel.lerp(0xFF1D0B33, 0xFFB066FF, f * 1.1f), 0.95f - 0.6f * f));
				}
			}
		});

		// A tilted ring of broken space
		ps.pushPose();
		ps.mulPose(Axis.XP.rotation(0.38f + 0.08f * sin(t * 0.9f)));
		ps.mulPose(Axis.ZP.rotation(0.22f));
		ps.mulPose(Axis.YP.rotation(t * 0.9f));
		Voxel.submit(ps, n, Voxel.glow(), Voxel.FULL_BRIGHT, e -> {
			for (int i = 0; i < 40; i++) {
				double g = i / 40.0 * Math.PI * 2;
				float al = 0.18f + 0.5f * (float) Math.pow(0.5 + 0.5 * Math.sin(g * 2 + t * 2.2), 2);
				e.box((float) Math.cos(g) * 5.1f - 0.42f, -0.06f, (float) Math.sin(g) * 5.1f - 0.42f, (float) Math.cos(g) * 5.1f + 0.42f, 0.06f, (float) Math.sin(g) * 5.1f + 0.42f, a(0xA04DFF, al));
			}
		});
		for (int i = 0; i < 6; i++) {
			final int k = i;
			ps.pushPose();
			ps.mulPose(Axis.YP.rotation(i * 1.0472f));
			ps.translate((5.1f + (i % 2) * 0.5f) / 16, 0.35f * sin(t * 2 + i * 1.9f) / 16, 0);
			ps.mulPose(Axis.XP.rotation(t * (0.8f + 0.2f * i)));
			ps.mulPose(Axis.ZP.rotation(0.7f + i));
			Voxel.submit(ps, n, Voxel.solid(), light, e -> {
				float s = 0.36f + 0.14f * (k % 3);
				e.box(-s, -s * 1.9f, -s, s, s * 1.9f, s, k % 2 == 0 ? 0xFF2E1256 : CRYSTAL);
			});
			Voxel.submit(ps, n, Voxel.glow(), Voxel.FULL_BRIGHT, e -> {
				float s = 0.22f + 0.10f * (k % 3);
				e.box(-s, -s * 3.4f, -s, s, s * 3.4f, s, a(0xD9A8FF, 0.75f));
			});
			ps.popPose();
		}
		ps.popPose();

		// Sparks spiralling in and swallowed
		Voxel.submit(ps, n, Voxel.glow(), Voxel.FULL_BRIGHT, e -> {
			for (int i = 0; i < 12; i++) {
				float p = (t * 0.33f + i * 0.0833f + (i % 3) * 0.11f) % 1, d = 8.5f * (1 - p) + 2.2f * p;
				float g = i * 2.4f + p * p * 5.5f, y = (((i * 37) % 11) / 11f - 0.5f) * 9 * (1 - p);
				e.cube(cos(g) * d, y, sin(g) * d, 0.5f * (1 - p * 0.6f), a(i % 3 == 0 ? 0xF3E4FF : 0xB066FF, Math.min(1, p * 4) * (1 - p * p * 0.7f)));
			}
		});
	}
}
