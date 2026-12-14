package dev.mikraze.hud.mixin;

import dev.mikraze.hud.module.Modules;
import net.minecraft.client.Minecraft;
import net.minecraft.world.entity.Entity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Entity.class)
public class EntityMixin {
	/** Freelook: while active, moving the mouse turns the camera, not you. */
	@Inject(method = "turn", at = @At("HEAD"), cancellable = true)
	private void mikraze$freelookTurn(double dx, double dy, CallbackInfo ci) {
		var fl = Modules.FREELOOK;
		if (fl.active && (Object) this == Minecraft.getInstance().player) {
			fl.turn(dx, dy);
			ci.cancel();
		}
	}
}
