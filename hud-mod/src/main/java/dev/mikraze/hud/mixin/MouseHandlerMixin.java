package dev.mikraze.hud.mixin;

import dev.mikraze.hud.MikrazeHud;
import dev.mikraze.hud.module.CpsTracker;
import dev.mikraze.hud.module.Modules;
import net.minecraft.client.Minecraft;
import net.minecraft.client.MouseHandler;
import net.minecraft.client.input.MouseButtonInfo;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(MouseHandler.class)
public class MouseHandlerMixin {
	/** Counts clicks for the CPS and Keystrokes modules (only while playing, not in menus). */
	@Inject(method = "onButton", at = @At("HEAD"))
	private void mikraze$countClicks(long window, MouseButtonInfo info, int action, CallbackInfo ci) {
		if (action == 1 && Minecraft.getInstance().screen == null) CpsTracker.click(info.button());
	}

	/** While zooming, the scroll wheel changes the zoom instead of the hotbar slot. */
	@Inject(method = "onScroll", at = @At("HEAD"), cancellable = true)
	private void mikraze$scrollZoom(long window, double dx, double dy, CallbackInfo ci) {
		var zoom = Modules.ZOOM;
		if (zoom.enabled && zoom.scroll.get() && MikrazeHud.ZOOM_KEY.isDown() && Minecraft.getInstance().screen == null && dy != 0) {
			zoom.scrollExtra = Math.max(0.4, Math.min(4.0, zoom.scrollExtra * (dy > 0 ? 1.15 : 1 / 1.15)));
			ci.cancel();
		}
	}
}
