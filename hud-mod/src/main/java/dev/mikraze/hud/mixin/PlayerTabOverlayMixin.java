package dev.mikraze.hud.mixin;

import dev.mikraze.hud.cosmetics.TabBadge;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Puts the Mikraze logo after Mikraze players' names in the tab list. */
@Mixin(PlayerTabOverlay.class)
public abstract class PlayerTabOverlayMixin {
	@Inject(method = "getNameForDisplay", at = @At("RETURN"), cancellable = true)
	private void mikraze$logo(PlayerInfo info, CallbackInfoReturnable<Component> cir) {
		var p = info.getProfile();
		Component out = TabBadge.decorate(cir.getReturnValue(), p.id(), p.name());
		if (out != cir.getReturnValue()) cir.setReturnValue(out);
	}
}
