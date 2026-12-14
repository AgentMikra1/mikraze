package dev.mikraze.hud.mixin;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.mojang.blaze3d.vertex.PoseStack;
import dev.mikraze.hud.MikrazeHud;
import dev.mikraze.hud.module.Modules;
import net.minecraft.client.Camera;
import net.minecraft.client.renderer.GameRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(GameRenderer.class)
public class GameRendererMixin {
	/** Zoom: divide the field of view while the zoom key is held. */
	@ModifyReturnValue(method = "getFov", at = @At("RETURN"))
	private float mikraze$zoom(float fov, Camera camera, float partialTick, boolean useFovSetting) {
		float z = Modules.ZOOM.update(MikrazeHud.ZOOM_KEY.isDown());
		return z > 1.001f ? fov / z : fov;
	}

	/** Hide Totem Pop: skip the big totem animation. */
	@Inject(method = "displayItemActivation", at = @At("HEAD"), cancellable = true)
	private void mikraze$hideTotem(net.minecraft.world.item.ItemStack stack, CallbackInfo ci) {
		if (Modules.HIDE_TOTEM.enabled && stack.is(net.minecraft.world.item.Items.TOTEM_OF_UNDYING)) ci.cancel();
	}

	/** No Hurt Cam: skip the screen shake when you take damage. */
	@Inject(method = "bobHurt", at = @At("HEAD"), cancellable = true)
	private void mikraze$noHurtCam(PoseStack pose, float partialTick, CallbackInfo ci) {
		if (Modules.NO_HURT_CAM.enabled) ci.cancel();
	}
}
