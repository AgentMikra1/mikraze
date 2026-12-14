package dev.mikraze.hud.mixin;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import dev.mikraze.hud.module.Modules;
import net.minecraft.client.Camera;
import net.minecraft.client.Minecraft;
import net.minecraft.world.entity.Entity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

@Mixin(Camera.class)
public class CameraMixin {
	/** Freelook: the camera uses the freelook angles instead of where the player faces. */
	@WrapOperation(method = "setup", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;getViewYRot(F)F"), require = 0)
	private float mikraze$freeYaw(Entity e, float partial, Operation<Float> original) {
		var fl = Modules.FREELOOK;
		return fl.active && e == Minecraft.getInstance().player ? fl.yaw : original.call(e, partial);
	}

	@WrapOperation(method = "setup", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;getViewXRot(F)F"), require = 0)
	private float mikraze$freePitch(Entity e, float partial, Operation<Float> original) {
		var fl = Modules.FREELOOK;
		return fl.active && e == Minecraft.getInstance().player ? fl.pitch : original.call(e, partial);
	}
}
