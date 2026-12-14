package dev.mikraze.hud.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import dev.mikraze.hud.module.Modules;
import net.minecraft.client.renderer.LightTexture;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Slice;

@Mixin(LightTexture.class)
public class LightTextureMixin {
	/** Fullbright: the lightmap reads a very high brightness instead of your Brightness setting.
	 *  Your real setting is never changed, so nothing odd gets saved to options.txt. */
	@ModifyExpressionValue(
		method = "updateLightTexture",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/OptionInstance;get()Ljava/lang/Object;", ordinal = 0),
		slice = @Slice(from = @At(value = "INVOKE", target = "Lnet/minecraft/client/Options;gamma()Lnet/minecraft/client/OptionInstance;")))
	private Object mikraze$fullbright(Object gamma) {
		return Modules.FULLBRIGHT.enabled ? Double.valueOf(16.0) : gamma;
	}
}
