package dev.mikraze.hud.mixin;

import com.mojang.authlib.GameProfile;
import dev.mikraze.hud.cosmetics.MikrazeSkins;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.world.entity.player.PlayerSkin;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Mikraze skins for offline accounts: the body, hands and tab list head all come from here. */
@Mixin(PlayerInfo.class)
public abstract class PlayerInfoMixin {
	@Shadow public abstract GameProfile getProfile();

	@Inject(method = "getSkin", at = @At("RETURN"), cancellable = true)
	private void mikraze$skin(CallbackInfoReturnable<PlayerSkin> cir) {
		PlayerSkin s = MikrazeSkins.apply(getProfile().id(), cir.getReturnValue());
		if (s != null) cir.setReturnValue(s);
	}
}
