package dev.mikraze.hud.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import dev.mikraze.hud.module.Modules;
import net.minecraft.client.renderer.MultiBufferSource;
import net.minecraft.client.renderer.ScreenEffectRenderer;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(ScreenEffectRenderer.class)
public class ScreenEffectRendererMixin {
	@Unique private static boolean mikraze$lowered;

	/** Low Fire: move the burning overlay down. */
	@Inject(method = "renderFire", at = @At("HEAD"))
	private static void mikraze$lowerFire(PoseStack pose, MultiBufferSource buffers, TextureAtlasSprite sprite, CallbackInfo ci) {
		mikraze$lowered = Modules.LOW_FIRE.enabled;
		if (mikraze$lowered) {
			pose.pushPose();
			pose.translate(0f, (float) (-Modules.LOW_FIRE.height.get() / 100.0), 0f);
		}
	}

	@Inject(method = "renderFire", at = @At("RETURN"))
	private static void mikraze$restoreFire(PoseStack pose, MultiBufferSource buffers, TextureAtlasSprite sprite, CallbackInfo ci) {
		if (mikraze$lowered) {
			pose.popPose();
			mikraze$lowered = false;
		}
	}
}
