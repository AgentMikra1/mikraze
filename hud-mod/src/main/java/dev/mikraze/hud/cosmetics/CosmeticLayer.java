package dev.mikraze.hud.cosmetics;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.math.Axis;
import java.util.UUID;
import net.minecraft.client.Minecraft;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.RenderLayerParent;
import net.minecraft.client.renderer.entity.layers.RenderLayer;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.world.entity.Entity;

/** Hats, wings and pets on Mikraze players. */
public class CosmeticLayer extends RenderLayer<AvatarRenderState, PlayerModel> {
	public CosmeticLayer(RenderLayerParent<AvatarRenderState, PlayerModel> parent) { super(parent); }

	/** The player behind a render state (works for the inventory preview too). */
	public static UUID uuidOf(AvatarRenderState st) {
		var level = Minecraft.getInstance().level;
		if (level == null) return null;
		Entity e = level.getEntity(st.id);
		return e == null ? null : e.getUUID();
	}

	private static float time() { return (System.currentTimeMillis() % 3_600_000L) / 1000f; }
	private static float sin(float x) { return (float) Math.sin(x); }

	@Override
	public void submit(PoseStack ps, SubmitNodeCollector nodes, int light, AvatarRenderState st, float yRot, float xRot) {
		if (st.isInvisible || st.isSpectator) return;
		UUID id = uuidOf(st);
		Catalog.Item hat = Wardrobe.item(id, Slot.HAT), wings = Wardrobe.item(id, Slot.WINGS), pet = Wardrobe.item(id, Slot.PET);
		Catalog.Item aura = Wardrobe.item(id, Slot.AURA);
		if (aura != null && !aura.collab().equals("mikra")) aura = null; // the others are particles (Effects)
		if (aura != null && !dev.mikraze.hud.module.Modules.COSMETICS.particles.get()) aura = null;
		if (hat == null && wings == null && pet == null && aura == null) return;
		float t = time() + (id == null ? 0 : (id.hashCode() & 255) / 40f);
		PlayerModel m = getParentModel();
		if (hat != null && st.headEquipment.isEmpty()) {
			ps.pushPose();
			m.head.translateAndRotate(ps);
			hat(hat.id(), ps, nodes, light, t);
			ps.popPose();
		}
		if (wings != null && !st.chestEquipment.is(net.minecraft.world.item.Items.ELYTRA)) {
			ps.pushPose();
			m.body.translateAndRotate(ps);
			boolean flying = st.fallFlyingTimeInTicks > 0 || !st.isInWater && st.walkAnimationSpeed > 0.6f;
			wings(wings.id(), ps, nodes, light, t, flying);
			ps.popPose();
		}
		if (aura != null) {
			ps.pushPose();
			MikraAuras.draw(aura.id(), ps, nodes, t);
			ps.popPose();
		}
		if (pet != null) {
			ps.pushPose();
			pet(pet.id(), ps, nodes, light, t);
			ps.popPose();
		}
	}

	// ------------------------------------------------------------ hats (head space: top of head y=-8, face at z=-4)

	private static void hat(String id, PoseStack ps, SubmitNodeCollector n, int light, float t) {
		switch (id) {
			case "tophat" -> Voxel.submit(ps, n, Voxel.solid(), light, e -> {
				e.box(-5.5f, -8.7f, -5.5f, 5.5f, -8.0f, 5.5f, 0xFF161616);
				e.box(-3.6f, -15f, -3.6f, 3.6f, -8.7f, 3.6f, 0xFF1C1C1C);
				e.box(-3.75f, -10.6f, -3.75f, 3.75f, -8.7f, 3.75f, 0xFFB01020);
			});
			case "crown" -> Voxel.submit(ps, n, Voxel.solid(), light, e -> {
				int gold = 0xFFFFC23D, dark = 0xFFC8901E;
				walls(e, -8.0f, -10.0f, 4.6f, 0.5f, gold);
				for (int i = -1; i <= 1; i++) {
					float o = i * 3.3f;
					float h = i == 0 ? 2.6f : 1.6f;
					e.box(o - 0.6f, -10 - h, -4.6f, o + 0.6f, -10, -4.1f, gold);
					e.box(o - 0.6f, -10 - h, 4.1f, o + 0.6f, -10, 4.6f, gold);
					e.box(-4.6f, -10 - h, o - 0.6f, -4.1f, -10, o + 0.6f, gold);
					e.box(4.1f, -10 - h, o - 0.6f, 4.6f, -10, o + 0.6f, gold);
				}
				e.box(-0.7f, -9.5f, -4.8f, 0.7f, -8.4f, -4.5f, 0xFFE0203A);
				e.box(-3.2f, -9.3f, -4.75f, -2.2f, -8.6f, -4.5f, 0xFF2E7BFF);
				e.box(2.2f, -9.3f, -4.75f, 3.2f, -8.6f, -4.5f, 0xFF2EC46B);
				e.box(-4.6f, -8.3f, -4.6f, 4.6f, -8.0f, 4.6f, dark);
			});
			case "halo" -> {
				ps.pushPose();
				ps.translate(0, (-12.5f + sin(t * 2) * 0.6f) / 16, 0);
				ps.mulPose(Axis.YP.rotation(t * 0.8f));
				Voxel.submit(ps, n, Voxel.glow(), Voxel.FULL_BRIGHT, e -> {
					for (int i = 0; i < 16; i++) {
						double a = i / 16.0 * Math.PI * 2;
						e.cube((float) Math.cos(a) * 4.6f, 0, (float) Math.sin(a) * 4.6f, 1.3f, 0xFFFFF6C8);
					}
				});
				ps.popPose();
			}
			case "horns" -> Voxel.submit(ps, n, Voxel.solid(), light, e -> {
				for (int s = -1; s <= 1; s += 2) {
					e.box(s * 2.4f, -8.6f, -1.6f, s * 4.2f, -10.4f, 0.4f, 0xFF8E0E1A);
					e.box(s * 3.1f, -10.4f, -1.3f, s * 4.7f, -12.0f, 0.2f, 0xFFA8121F);
					e.box(s * 3.9f, -12.0f, -1.0f, s * 5.0f, -13.4f, -0.1f, 0xFFC4182A);
					e.box(s * 4.5f, -13.4f, -0.8f, s * 5.2f, -14.4f, -0.3f, 0xFF2A0508);
				}
			});
			case "catears" -> Voxel.submit(ps, n, Voxel.solid(), light, e -> {
				for (int s = -1; s <= 1; s += 2) {
					e.box(s * 1.2f, -8.6f, -1.0f, s * 4.4f, -9.8f, 0.8f, 0xFF2A2A2A);
					e.box(s * 1.8f, -9.8f, -0.8f, s * 4.2f, -11.0f, 0.6f, 0xFF2A2A2A);
					e.box(s * 2.6f, -11.0f, -0.6f, s * 4.0f, -12.2f, 0.4f, 0xFF2A2A2A);
					e.box(s * 2.0f, -9.0f, -1.15f, s * 3.8f, -10.6f, -0.95f, 0xFFFF9AC2);
				}
			});
			case "bunny" -> Voxel.submit(ps, n, Voxel.solid(), light, e -> {
				e.box(1.2f, -17f, -0.7f, 3.4f, -8.4f, 0.7f, 0xFFF4F4F4);
				e.box(1.7f, -16f, -0.85f, 2.9f, -9.2f, -0.7f, 0xFFFFB0CC);
				e.box(-3.4f, -12.5f, -0.7f, -1.2f, -8.4f, 0.7f, 0xFFF4F4F4);
				e.box(-6.4f, -13.4f, -0.7f, -3.0f, -11.4f, 0.7f, 0xFFF4F4F4);
				e.box(-2.9f, -12f, -0.85f, -1.7f, -9.2f, -0.7f, 0xFFFFB0CC);
			});
			case "party" -> Voxel.submit(ps, n, Voxel.solid(), light, e -> {
				int[] cols = {0xFF4FC3FF, 0xFFFF5FBF, 0xFFFFD02A};
				for (int i = 0; i < 7; i++) {
					float w = 3.4f - i * 0.45f;
					e.box(-w, -9f - i * 1.1f, -w, w, -8f - i * 1.1f, w, cols[i % 3]);
				}
				e.cube(0, -16.6f, 0, 1.6f, 0xFFFFFFFF);
			});
			case "wizard" -> Voxel.submit(ps, n, Voxel.solid(), light, e -> {
				e.box(-6.2f, -8.7f, -6.2f, 6.2f, -8.0f, 6.2f, 0xFF4A1886);
				for (int i = 0; i < 8; i++) {
					float w = 3.9f - i * 0.45f, lean = i > 4 ? (i - 4) * 0.9f : 0;
					e.box(-w + lean, -9.5f - i * 1.3f, -w + lean * 0.4f, w + lean, -8.6f - i * 1.3f, w + lean * 0.4f, i % 3 == 1 ? 0xFF6A2CC0 : 0xFF5A1F9C);
				}
				e.box(-1.0f, -12f, -3.6f, 0.0f, -11f, -3.3f, 0xFFFFE08A);
				e.box(1.4f, -14.2f, -2.8f, 2.2f, -13.4f, -2.5f, 0xFFFFE08A);
				e.box(-2.6f, -10.2f, -3.9f, -1.8f, -9.4f, -3.6f, 0xFFFFE08A);
			});
			case "viking" -> Voxel.submit(ps, n, Voxel.solid(), light, e -> {
				e.box(-4.5f, -9.6f, -4.5f, 4.5f, -7.4f, 4.5f, 0xFF8E8E92);
				e.box(-3.2f, -10.4f, -3.2f, 3.2f, -9.6f, 3.2f, 0xFF9E9EA4);
				e.box(-4.7f, -7.9f, -4.7f, 4.7f, -7.1f, 4.7f, 0xFF6A4424);
				e.box(-0.5f, -7.4f, -4.9f, 0.5f, -4.6f, -4.5f, 0xFF8E8E92);
				for (int s = -1; s <= 1; s += 2) {
					e.box(s * 4.5f, -9.2f, -0.8f, s * 6.2f, -7.8f, 0.8f, 0xFFF0E6D2);
					e.box(s * 6.0f, -11.2f, -0.6f, s * 7.0f, -9.0f, 0.6f, 0xFFF0E6D2);
					e.box(s * 6.4f, -12.6f, -0.4f, s * 7.0f, -11.2f, 0.4f, 0xFFDCCFB4);
				}
			});
			case "santa" -> Voxel.submit(ps, n, Voxel.solid(), light, e -> {
				e.box(-4.7f, -8.9f, -4.7f, 4.7f, -7.6f, 4.7f, 0xFFF4F4F4);
				for (int i = 0; i < 6; i++) {
					float w = 4.2f - i * 0.6f, back = i * 0.7f;
					e.box(-w, -10f - i * 1.1f, -w + back, w, -8.9f - i * 1.1f, w + back, 0xFFD0202A);
				}
				e.box(-0.8f, -16.6f, 3.0f, 0.8f, -15.2f, 6.6f, 0xFFD0202A);
				e.cube(0, -15.8f, 7.2f, 2.0f, 0xFFF4F4F4);
			});
			case "headphones" -> Voxel.submit(ps, n, Voxel.solid(), light, e -> {
				e.box(-4.9f, -9.2f, -0.9f, 4.9f, -8.3f, 0.9f, 0xFF2A2A2A);
				for (int s = -1; s <= 1; s += 2) {
					e.box(s * 4.3f, -9.0f, -0.8f, s * 5.0f, -5.0f, 0.8f, 0xFF2A2A2A);
					e.box(s * 4.2f, -5.4f, -2.0f, s * 5.8f, -1.4f, 2.0f, 0xFF1A1A1A);
					e.box(s * 5.8f, -4.6f, -1.2f, s * 6.0f, -2.2f, 1.2f, 0xFFFF5A1F);
				}
			});
			case "flamecrown" -> Voxel.submit(ps, n, Voxel.glow(), Voxel.FULL_BRIGHT, e -> {
				for (int i = 0; i < 12; i++) {
					double a = i / 12.0 * Math.PI * 2;
					float x = (float) Math.cos(a) * 4.0f, z = (float) Math.sin(a) * 4.0f;
					float h = 2.2f + 1.6f * (0.5f + 0.5f * sin(t * 7 + i * 1.7f)) + (i % 2) * 0.8f;
					e.box(x - 0.7f, -8.2f - h * 0.55f, z - 0.7f, x + 0.7f, -8.2f, z + 0.7f, 0xF0FF5A1F);
					e.box(x - 0.5f, -8.2f - h, z - 0.5f, x + 0.5f, -8.2f - h * 0.55f, z + 0.5f, 0xE0FFC23D);
				}
			});
			default -> {}
		}
	}

	/** Four thin walls around the head (crowns, bands). */
	private static void walls(Voxel.Emit e, float y1, float y0, float half, float thick, int c) {
		e.box(-half, y0, -half, half, y1, -half + thick, c);
		e.box(-half, y0, half - thick, half, y1, half, c);
		e.box(-half, y0, -half, -half + thick, y1, half, c);
		e.box(half - thick, y0, -half, half, y1, half, c);
	}

	// ------------------------------------------------------------ wings (body space: back at z=+2)

	private static void wings(String id, PoseStack ps, SubmitNodeCollector n, int light, float t, boolean flying) {
		float speed = flying ? 9f : 2.2f, amp = flying ? 0.55f : 0.16f;
		for (int side = -1; side <= 1; side += 2) {
			ps.pushPose();
			ps.translate(side * 1.6f / 16, 3.2f / 16, 2.3f / 16);
			float open = 0.35f + amp * sin(t * speed);
			ps.mulPose(Axis.YP.rotation(side * -open));
			ps.mulPose(Axis.ZP.rotation(side * -0.12f));
			final int sgn = side;
			switch (id) {
				case "angel" -> Voxel.submit(ps, n, Voxel.solid(), light, e -> {
					float[][] f = {{0, -5, 6}, {3.5f, -8, 8}, {7, -10, 8}, {10.5f, -11, 5}, {13.5f, -11, 1}, {16, -10, -3}};
					for (int i = 0; i < f.length - 1; i++) {
						float x0 = f[i][0], x1 = f[i + 1][0];
						e.box(sgn * x0, f[i][1], 0, sgn * x1, f[i][2], 0.9f, 0xFFF6F6F6);
						e.box(sgn * x0, f[i][2], 0.1f, sgn * x1, f[i][2] + 2.2f, 0.8f, 0xFFDCDCE4);
					}
				});
				case "ember" -> Voxel.submit(ps, n, Voxel.glow(), Voxel.FULL_BRIGHT, e -> {
					for (int i = 0; i < 7; i++) {
						float x0 = i * 2.4f, top = -4 - i * 1.3f + (i > 4 ? (i - 4) * 2.5f : 0);
						float bottom = 7 - i * 1.4f + 0.8f * sin(t * 6 + i);
						for (int k = 0; k < 3; k++) {
							float y0 = top + (bottom - top) * k / 3f, y1 = top + (bottom - top) * (k + 1) / 3f;
							e.box(sgn * x0, y0, 0, sgn * (x0 + 2.4f), y1, 0.7f, Voxel.lerp(0xFFFFE08A, 0xFFFF2D55, (k + i * 0.3f) / 4.5f));
						}
					}
				});
				case "dragon", "bat" -> {
					boolean dragon = id.equals("dragon");
					int bone = dragon ? 0xFF4A0A10 : 0xFF141014, skin = dragon ? 0xC08A1420 : 0xD0241C24;
					float size = dragon ? 1f : 0.75f;
					Voxel.submit(ps, n, Voxel.solid(), light, e -> {
						e.box(0, -3 * size, 0, sgn * 15 * size, -1.8f * size, 1.0f, bone);
						for (int i = 1; i <= 3; i++) e.box(sgn * i * 4.5f * size, -2.6f * size, 0.1f, sgn * (i * 4.5f + 0.8f) * size, (7 - i) * size, 0.9f, bone);
					});
					Voxel.submit(ps, n, Voxel.clear(), light, e -> {
						for (int i = 0; i < 4; i++) {
							float x0 = i * 4.5f * size, x1 = Math.min(15, (i + 1) * 4.5f) * size;
							float bottom = (7 - i * 1.5f) * size;
							e.box(sgn * x0, -1.8f * size, 0.3f, sgn * x1, bottom - 1.2f * size, 0.6f, skin);
							e.box(sgn * (x0 + 0.8f * size), bottom - 1.2f * size, 0.3f, sgn * (x1 - 0.8f * size), bottom, 0.6f, skin);
						}
					});
				}
				case "butterfly" -> Voxel.submit(ps, n, Voxel.clear(), light, e -> {
					e.box(0, -9, 0.2f, sgn * 10, 0, 0.6f, 0xC09B5CFF);
					e.box(sgn * 1, -8, 0.15f, sgn * 9, -1, 0.65f, 0xC0C59BFF);
					e.box(0, 0, 0.2f, sgn * 7, 7, 0.6f, 0xC0FF5FBF);
					e.box(sgn * 5, -6, 0.1f, sgn * 7, -4, 0.7f, 0xF0FFFFFF);
					e.box(sgn * 3, 2, 0.1f, sgn * 4.5f, 3.5f, 0.7f, 0xF0FFE08A);
				});
				default -> {}
			}
			ps.popPose();
		}
	}

	// ------------------------------------------------------------ pets (beside your shoulder)

	private static void pet(String id, PoseStack ps, SubmitNodeCollector n, int light, float t) {
		ps.translate(-11f / 16, (-3f + sin(t * 2.2f) * 1.2f) / 16, 2f / 16);
		ps.mulPose(Axis.YP.rotation(sin(t * 0.7f) * 0.4f));
		switch (id) {
			case "ember" -> {
				Voxel.submit(ps, n, Voxel.glow(), Voxel.FULL_BRIGHT, e -> {
					e.cube(0, 0, 0, 4.2f, 0xF0FF7A2E);
					e.cube(0, -0.4f, 0, 3.0f, 0xF0FFC23D);
					float a = t * 3;
					e.cube((float) Math.cos(a) * 4, -1.5f + sin(t * 5), (float) Math.sin(a) * 4, 0.8f, 0xF0FFE08A);
				});
				eyes(ps, n, 2.2f, 0xFF2A0606);
			}
			case "ghost" -> {
				Voxel.submit(ps, n, Voxel.clear(), Voxel.FULL_BRIGHT, e -> {
					e.box(-2.5f, -3, -2.5f, 2.5f, 2, 2.5f, 0xB0F4F4FF);
					for (int i = 0; i < 3; i++) {
						float x = -2.5f + i * 1.8f, d = 0.8f + 0.6f * sin(t * 4 + i);
						e.box(x, 2, -2.5f, x + 1.4f, 2 + d, 2.5f, 0xB0F4F4FF);
					}
				});
				eyes(ps, n, 2.6f, 0xFF101018);
			}
			case "slime" -> {
				Voxel.submit(ps, n, Voxel.solid(), light, e -> e.cube(0, 0.5f, 0, 2.0f, 0xFF3E8E2A));
				Voxel.submit(ps, n, Voxel.clear(), light, e -> {
					float sq = 1 + 0.08f * sin(t * 6);
					e.box(-2.6f * sq, -2.6f / sq + 0.4f, -2.6f * sq, 2.6f * sq, 2.6f, 2.6f * sq, 0xA06CD24A);
				});
				eyes(ps, n, 2.7f, 0xFF15300F);
			}
			case "blaze" -> {
				Voxel.submit(ps, n, Voxel.solid(), light, e -> e.cube(0, 0, 0, 3.4f, 0xFFFFC23D));
				Voxel.submit(ps, n, Voxel.glow(), Voxel.FULL_BRIGHT, e -> {
					for (int i = 0; i < 4; i++) {
						double a = t * 2.5 + i * Math.PI / 2;
						float x = (float) Math.cos(a) * 3.6f, z = (float) Math.sin(a) * 3.6f;
						e.box(x - 0.45f, 0.5f + sin(t * 4 + i), z - 0.45f, x + 0.45f, 4f + sin(t * 4 + i), z + 0.45f, 0xF0FF7A2E);
					}
				});
				eyes(ps, n, 1.8f, 0xFF3A1A06);
			}
			case "bee" -> {
				Voxel.submit(ps, n, Voxel.solid(), light, e -> {
					e.box(-2, -1.5f, -2.5f, 2, 1.5f, 2.5f, 0xFFFFD02A);
					e.box(-2.05f, -1.55f, -0.6f, 2.05f, 1.55f, 0.4f, 0xFF1A1A1A);
					e.box(-2.05f, -1.55f, 1.5f, 2.05f, 1.55f, 2.2f, 0xFF1A1A1A);
					e.box(-0.3f, -0.3f, 2.5f, 0.3f, 0.3f, 3.3f, 0xFF1A1A1A);
				});
				Voxel.submit(ps, n, Voxel.clear(), light, e -> {
					float f = 0.6f * sin(t * 40);
					e.box(-0.2f, -1.6f - 2.5f, -1, -2.6f, -1.6f + f, 1, 0x90E6F6FF);
					e.box(0.2f, -1.6f - 2.5f, -1, 2.6f, -1.6f + f, 1, 0x90E6F6FF);
				});
				eyes(ps, n, 2.6f, 0xFF101010);
			}
			case "dune_void" -> VoidPet.draw(ps, n, light, t);
			default -> {}
		}
	}

	private static void eyes(PoseStack ps, SubmitNodeCollector n, float front, int c) {
		Voxel.submit(ps, n, Voxel.solid(), Voxel.FULL_BRIGHT, e -> {
			e.box(-1.4f, -1.0f, -front - 0.15f, -0.5f, 0.2f, -front + 0.05f, c);
			e.box(0.5f, -1.0f, -front - 0.15f, 1.4f, 0.2f, -front + 0.05f, c);
		});
	}
}
