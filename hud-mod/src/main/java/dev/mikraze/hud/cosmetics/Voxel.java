package dev.mikraze.hud.cosmetics;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.rendertype.RenderType;
import net.minecraft.client.renderer.rendertype.RenderTypes;
import net.minecraft.client.renderer.texture.OverlayTexture;
import net.minecraft.resources.Identifier;
import org.joml.Vector3f;

/** Draws coloured boxes (in model pixels) for hats, wings and pets: no model files needed. */
final class Voxel {
	private Voxel() {}
	static final Identifier WHITE = Identifier.fromNamespaceAndPath("mikraze", "textures/cosmetics/white.png");
	static final int FULL_BRIGHT = 0xF000F0;

	static RenderType solid() { return RenderTypes.entityCutoutNoCull(WHITE); }
	static RenderType clear() { return RenderTypes.entityTranslucent(WHITE); }
	static RenderType glow() { return RenderTypes.eyes(WHITE); } // full light, never shaded

	interface Draw { void draw(Emit e); }

	static void submit(PoseStack ps, SubmitNodeCollector nodes, RenderType type, int light, Draw d) {
		// See-through parts go after everything solid; otherwise what's behind them can paint over them.
		int order = type == glow() ? 2 : type == clear() ? 1 : 0;
		nodes.order(order).submitCustomGeometry(ps, type, (pose, vc) -> d.draw(new Emit(pose, vc, light)));
	}

	static final class Emit {
		private final PoseStack.Pose pose;
		private final VertexConsumer vc;
		private final int light;
		private final Vector3f v = new Vector3f();

		Emit(PoseStack.Pose pose, VertexConsumer vc, int light) { this.pose = pose; this.vc = vc; this.light = light; }

		/** A box from (x0,y0,z0) to (x1,y1,z1) in model pixels (y points down). */
		void box(float x0, float y0, float z0, float x1, float y1, float z1, int argb) {
			float ax = Math.min(x0, x1) / 16, bx = Math.max(x0, x1) / 16;
			float ay = Math.min(y0, y1) / 16, by = Math.max(y0, y1) / 16;
			float az = Math.min(z0, z1) / 16, bz = Math.max(z0, z1) / 16;
			int top = argb, side = shade(argb, 0.86f), bottom = shade(argb, 0.7f);
			quad(ax, ay, az, bx, ay, az, bx, ay, bz, ax, ay, bz, 0, -1, 0, top);     // top (y is down)
			quad(ax, by, az, ax, by, bz, bx, by, bz, bx, by, az, 0, 1, 0, bottom);
			quad(ax, ay, az, ax, by, az, bx, by, az, bx, ay, az, 0, 0, -1, side);    // front
			quad(ax, ay, bz, bx, ay, bz, bx, by, bz, ax, by, bz, 0, 0, 1, side);
			quad(ax, ay, az, ax, ay, bz, ax, by, bz, ax, by, az, -1, 0, 0, shade(argb, 0.93f));
			quad(bx, ay, az, bx, by, az, bx, by, bz, bx, ay, bz, 1, 0, 0, shade(argb, 0.93f));
		}

		/** A cube of size s centred on (x, y, z). */
		void cube(float x, float y, float z, float s, int argb) {
			box(x - s / 2, y - s / 2, z - s / 2, x + s / 2, y + s / 2, z + s / 2, argb);
		}

		/** Only the far walls of a box: a glow around something that doesn't cover it. Use with glow(). */
		void aura(float h, int argb) {
			float k = h / 16;
			quad(-k, -k, -k, -k, -k, k, k, -k, k, k, -k, -k, 0, 1, 0, argb);
			quad(-k, k, -k, k, k, -k, k, k, k, -k, k, k, 0, -1, 0, argb);
			quad(-k, -k, -k, k, -k, -k, k, k, -k, -k, k, -k, 0, 0, 1, argb);
			quad(-k, -k, k, -k, k, k, k, k, k, k, -k, k, 0, 0, -1, argb);
			quad(-k, -k, -k, -k, k, -k, -k, k, k, -k, -k, k, 1, 0, 0, argb);
			quad(k, -k, -k, k, -k, k, k, k, k, k, k, -k, -1, 0, 0, argb);
		}

		private void quad(float x1, float y1, float z1, float x2, float y2, float z2, float x3, float y3, float z3,
				float x4, float y4, float z4, float nx, float ny, float nz, int c) {
			vert(x1, y1, z1, nx, ny, nz, c);
			vert(x2, y2, z2, nx, ny, nz, c);
			vert(x3, y3, z3, nx, ny, nz, c);
			vert(x4, y4, z4, nx, ny, nz, c);
		}

		private void vert(float x, float y, float z, float nx, float ny, float nz, int c) {
			pose.pose().transformPosition(x, y, z, v);
			vc.addVertex(v.x, v.y, v.z).setColor(c).setUv(0.5f, 0.5f).setOverlay(OverlayTexture.NO_OVERLAY)
				.setLight(light).setNormal(pose, nx, ny, nz);
		}
	}

	static int shade(int argb, float k) {
		int a = argb >>> 24, r = (int) ((argb >> 16 & 255) * k), g = (int) ((argb >> 8 & 255) * k), b = (int) ((argb & 255) * k);
		return a << 24 | r << 16 | g << 8 | b;
	}

	static int lerp(int a, int b, float t) {
		t = Math.max(0, Math.min(1, t));
		int aa = a >>> 24, ar = a >> 16 & 255, ag = a >> 8 & 255, ab = a & 255;
		int ba = b >>> 24, br = b >> 16 & 255, bg = b >> 8 & 255, bb = b & 255;
		return (int) (aa + (ba - aa) * t) << 24 | (int) (ar + (br - ar) * t) << 16 | (int) (ag + (bg - ag) * t) << 8 | (int) (ab + (bb - ab) * t);
	}
}
