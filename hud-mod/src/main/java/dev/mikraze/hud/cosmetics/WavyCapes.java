package dev.mikraze.hud.cosmetics;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import dev.mikraze.hud.module.Modules;
import java.util.UUID;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.client.renderer.rendertype.RenderTypes;
import net.minecraft.client.renderer.texture.OverlayTexture;
import net.minecraft.resources.Identifier;
import org.joml.Vector3f;

/**
 * Draws capes as cloth: the cape is cut into strips that each bend a little further than the one above,
 * with waves running down it (a slow breeze when you stand, quick flutter when you run or fly).
 * It only depends on the render state and the clock, so it costs no simulation and works in previews.
 * Also draws HD capes (cloth plus animated glow), wavy or not.
 */
public final class WavyCapes {
	private WavyCapes() {}

	/** The Wavey Capes mod does the same for normal capes; let it. */
	private static final boolean OTHER_MOD = FabricLoader.getInstance().isModLoaded("waveycapes");
	private static final float W = 10, H = 16;

	/** Draws the cape if it's ours to draw; false leaves it to Minecraft. The pose is at the player model. */
	public static boolean submit(PoseStack ps, SubmitNodeCollector nodes, int light, AvatarRenderState st, PlayerModel model, boolean overArmor) {
		UUID id = CosmeticLayer.uuidOf(st);
		Catalog.Item cape = Wardrobe.item(id, Slot.CAPE);
		boolean hd = cape != null && cape.hd();
		boolean wavy = Modules.COSMETICS.enabled && Modules.COSMETICS.wavyCapes.get();
		// Simple capes keep Minecraft's own drawing when they don't wave, or need a glowing outline.
		if (!hd && (!wavy || OTHER_MOD || st.outlineColor != 0)) return false;

		boolean far = st.distanceToCameraSq > 20 * 20;
		Cloth c = new Cloth(far ? 8 : 16, far ? 2 : 6);
		c.shape(st, wavy, id == null ? 0 : (id.hashCode() & 1023) / 37f);

		ps.pushPose();
		if (overArmor) ps.translate(0, -0.053125f, 0.06875f);
		model.body.translateAndRotate(ps);
		Identifier still = st.skin.cape().texturePath();
		nodes.submitCustomGeometry(ps, RenderTypes.entityCutoutNoCull(still), (pose, vc) -> {
			Pen p = new Pen(pose, vc, light);
			if (!hd) c.outside(p, 1 / 64f, 1 / 32f, 11 / 64f, 17 / 32f, 0);
			c.inside(p);
			c.edges(p);
		});
		if (hd) {
			nodes.submitCustomGeometry(ps, RenderTypes.entityCutoutNoCull(Capes.base(cape)), (pose, vc) -> c.outside(new Pen(pose, vc, light), 0, 0, 1, 1, 0));
			int f = Capes.frame(cape), rows = Capes.rows(cape);
			// Half a pixel in from the frame's edge, so neighbouring frames never bleed in.
			float mx = 0.5f / (far ? 320 : 1280), my = 0.5f / ((far ? 64 : 256) * rows);
			float u0 = f % Capes.SHEET_COLS / (float) Capes.SHEET_COLS, v0 = f / Capes.SHEET_COLS / (float) rows;
			float lift = 0.04f + (float) Math.sqrt(st.distanceToCameraSq) * 0.008f;
			nodes.order(1).submitCustomGeometry(ps, RenderTypes.eyes(Capes.glow(cape, far)), (pose, vc) ->
				c.outside(new Pen(pose, vc, Voxel.FULL_BRIGHT), u0 + mx, v0 + my, u0 + 1f / Capes.SHEET_COLS - mx, v0 + 1f / rows - my, lift));
		}
		ps.popPose();
		return true;
	}

	/** The cape's middle surface as a grid of points (model pixels: y down, z away from the back). */
	private static final class Cloth {
		final int rows, cols;
		final float[][] x, y, z, nx, ny, nz;

		Cloth(int rows, int cols) {
			this.rows = rows;
			this.cols = cols;
			x = new float[rows + 1][cols + 1]; y = new float[rows + 1][cols + 1]; z = new float[rows + 1][cols + 1];
			nx = new float[rows + 1][cols + 1]; ny = new float[rows + 1][cols + 1]; nz = new float[rows + 1][cols + 1];
		}

		void shape(AvatarRenderState st, boolean wavy, float seed) {
			double t = System.nanoTime() / 1e9 % 100_000 + seed;
			// Minecraft's own cape angles: how far it lifts, and how it swings sideways in turns.
			double lift = Math.toRadians(6 + st.capeLean / 2 + st.capeFlap), side = Math.toRadians(st.capeLean2 / 2);
			double move = Math.min(1, Math.max(st.walkAnimationSpeed, st.capeLean / 90f));
			double step = H / rows, cy = 0, cz = 0, cx = 0;
			for (int r = 0; r <= rows; r++) {
				double s = r / (double) rows, ripple = 0, a = lift;
				if (wavy) {
					double grow = Math.pow(s, 0.8);
					a = lift * (0.65 + 0.65 * s)
						+ grow * (0.10 + 0.10 * move) * Math.sin(1.9 * t - 4.0 * s)
						+ grow * 0.05 * Math.sin(0.83 * t - 2.1 * s + 1.3)
						+ grow * 0.30 * move * Math.sin(8.3 * t - 6.5 * s);
					ripple = s * (0.32 + 0.55 * move);
				}
				if (r > 0) {
					cy += step * Math.cos(a) * Math.cos(side);
					cz += step * Math.sin(a) * Math.cos(side);
					cx -= step * Math.sin(side);
					if (cz < 0) cz = 0; // never into the player's back
				}
				for (int c = 0; c <= cols; c++) {
					double u = c / (double) cols - 0.5;
					double across = ripple == 0 ? 0 : ripple * (Math.sin(u * 6.5 + 1.6 * t - 3.2 * s) * 0.6 + Math.sin(u * 4 - 2.3 * t + 5 * s) * 0.4);
					x[r][c] = (float) (cx + u * W * Math.cos(side));
					y[r][c] = (float) (cy - across * Math.sin(a));
					z[r][c] = (float) (2.0 + Math.max(0, cz + across * Math.cos(a) + u * W * Math.sin(side) * s));
				}
			}
			for (int r = 0; r <= rows; r++) for (int c = 0; c <= cols; c++) {
				int r0 = Math.max(0, r - 1), r1 = Math.min(rows, r + 1), c0 = Math.max(0, c - 1), c1 = Math.min(cols, c + 1);
				float ax = x[r][c1] - x[r][c0], ay = y[r][c1] - y[r][c0], az = z[r][c1] - z[r][c0];
				float bx = x[r1][c] - x[r0][c], by = y[r1][c] - y[r0][c], bz = z[r1][c] - z[r0][c];
				float ox = ay * bz - az * by, oy = az * bx - ax * bz, oz = ax * by - ay * bx;
				float len = Math.max(1e-5f, (float) Math.sqrt(ox * ox + oy * oy + oz * oz));
				nx[r][c] = ox / len; ny[r][c] = oy / len; nz[r][c] = oz / len;
			}
		}

		/** One point, pushed out along its normal. The cape is one pixel thick: 0 is its inside, 1 its outside. */
		private void at(Pen p, int r, int c, float out, float u, float v, float side) {
			p.vert(x[r][c] + nx[r][c] * out, y[r][c] + ny[r][c] * out, z[r][c] + nz[r][c] * out, nx[r][c] * side, ny[r][c] * side, nz[r][c] * side, u, v);
		}

		/** The side everyone sees (corner order matters: the glow only draws faces that look at you). Seen from behind, the picture's left is the player's left (+x). */
		void outside(Pen p, float u0, float v0, float u1, float v1, float lift) {
			float o = 1 + lift;
			for (int r = 0; r < rows; r++) for (int c = 0; c < cols; c++) {
				float ua = u1 + (u0 - u1) * c / cols, ub = u1 + (u0 - u1) * (c + 1) / cols;
				float va = v0 + (v1 - v0) * r / rows, vb = v0 + (v1 - v0) * (r + 1) / rows;
				at(p, r, c, o, ua, va, 1);
				at(p, r, c + 1, o, ub, va, 1);
				at(p, r + 1, c + 1, o, ub, vb, 1);
				at(p, r + 1, c, o, ua, vb, 1);
			}
		}

		void inside(Pen p) {
			for (int r = 0; r < rows; r++) for (int c = 0; c < cols; c++) {
				float ua = (12 + 10f * c / cols) / 64, ub = (12 + 10f * (c + 1) / cols) / 64;
				float va = (1 + 16f * r / rows) / 32, vb = (1 + 16f * (r + 1) / rows) / 32;
				at(p, r, c, 0, ua, va, -1);
				at(p, r + 1, c, 0, ua, vb, -1);
				at(p, r + 1, c + 1, 0, ub, vb, -1);
				at(p, r, c + 1, 0, ub, va, -1);
			}
		}

		void edges(Pen p) {
			for (int r = 0; r < rows; r++) {
				float va = (1 + 16f * r / rows) / 32, vb = (1 + 16f * (r + 1) / rows) / 32;
				edge(p, r, 0, r + 1, 0, -1, 0, 11.5f / 64, va, 11.5f / 64, vb);
				edge(p, r, cols, r + 1, cols, 1, 0, 0.5f / 64, va, 0.5f / 64, vb);
			}
			for (int c = 0; c < cols; c++) {
				float ua = (11 - 10f * c / cols) / 64, ub = (11 - 10f * (c + 1) / cols) / 64, top = 0.5f / 32;
				edge(p, 0, c, 0, c + 1, 0, -1, ua, top, ub, top);
				edge(p, rows, c, rows, c + 1, 0, 1, ua + 10f / 64, top, ub + 10f / 64, top);
			}
		}

		private void edge(Pen p, int r0, int c0, int r1, int c1, float ex, float ey, float u0, float v0, float u1, float v1) {
			for (int k = 0; k < 4; k++) {
				int r = k < 2 ? r0 : r1, c = k < 2 ? c0 : c1;
				float o = k == 0 || k == 3 ? 0 : 1;
				p.vert(x[r][c] + nx[r][c] * o, y[r][c] + ny[r][c] * o, z[r][c] + nz[r][c] * o, ex, ey, 0, k < 2 ? u0 : u1, k < 2 ? v0 : v1);
			}
		}
	}

	private static final class Pen {
		private final PoseStack.Pose pose;
		private final VertexConsumer vc;
		private final int light;
		private final Vector3f v = new Vector3f();

		Pen(PoseStack.Pose pose, VertexConsumer vc, int light) { this.pose = pose; this.vc = vc; this.light = light; }

		void vert(float x, float y, float z, float nx, float ny, float nz, float u, float w) {
			pose.pose().transformPosition(x / 16, y / 16, z / 16, v);
			vc.addVertex(v.x, v.y, v.z).setColor(0xFFFFFFFF).setUv(u, w).setOverlay(OverlayTexture.NO_OVERLAY).setLight(light).setNormal(pose, nx, ny, nz);
		}
	}
}
