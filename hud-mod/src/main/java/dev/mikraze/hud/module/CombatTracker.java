package dev.mikraze.hud.module;

import net.fabricmc.fabric.api.event.player.AttackEntityCallback;
import net.minecraft.client.Minecraft;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;

/** Watches your hits for the Combo and Reach modules. */
public final class CombatTracker {
	private CombatTracker() {}

	private static LivingEntity target;
	private static int targetHurt, selfHurt, combo;
	private static long lastHit, lastLanded;
	private static double reach = -1;

	public static void register() {
		AttackEntityCallback.EVENT.register((player, level, hand, entity, hit) -> {
			if (level.isClientSide() && player == Minecraft.getInstance().player) onAttack(entity);
			return InteractionResult.PASS;
		});
	}

	private static void onAttack(Entity e) {
		var p = Minecraft.getInstance().player;
		if (p == null) return;
		Vec3 eye = p.getEyePosition();
		AABB b = e.getBoundingBox();
		double x = Math.max(b.minX, Math.min(eye.x, b.maxX));
		double y = Math.max(b.minY, Math.min(eye.y, b.maxY));
		double z = Math.max(b.minZ, Math.min(eye.z, b.maxZ));
		reach = eye.distanceTo(new Vec3(x, y, z));
		lastHit = System.currentTimeMillis();
		if (e instanceof LivingEntity le) {
			if (le != target) { target = le; targetHurt = le.hurtTime; }
		}
	}

	/** Runs every tick: a hit "lands" when the target's hurt animation starts. */
	public static void tick() {
		var p = Minecraft.getInstance().player;
		if (p == null) { combo = 0; target = null; return; }
		if (p.hurtTime > selfHurt) combo = 0; // you got hit
		selfHurt = p.hurtTime;
		if (target != null) {
			if (target.isRemoved() || !target.isAlive()) target = null;
			else {
				if (target.hurtTime > targetHurt && System.currentTimeMillis() - lastHit < 1500) {
					combo++;
					lastLanded = System.currentTimeMillis();
				}
				targetHurt = target.hurtTime;
			}
		}
		if (combo > 0 && System.currentTimeMillis() - lastLanded > 3000) combo = 0;
	}

	public static int combo() { return combo; }
	public static double lastReach() { return reach; }
	public static long sinceHit() { return System.currentTimeMillis() - lastHit; }
}
