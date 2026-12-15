package dev.mikraze.hud.mixin;

import dev.mikraze.hud.cosmetics.CosmeticLayer;
import dev.mikraze.hud.cosmetics.Emotes;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Poses arms, legs and head for emotes. */
@Mixin(PlayerModel.class)
public abstract class PlayerModelMixin {
	@Inject(method = "setupAnim(Lnet/minecraft/client/renderer/entity/state/AvatarRenderState;)V", at = @At("TAIL"))
	private void mikraze$emote(AvatarRenderState state, CallbackInfo ci) {
		Emotes.Frame f = Emotes.frame(CosmeticLayer.uuidOf(state));
		if (f != null) Emotes.apply((PlayerModel) (Object) this, f);
	}
}
