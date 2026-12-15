package dev.mikraze.hud.mixin;

import dev.mikraze.hud.TitleGate;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.Screen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Shows the Mikraze home screen wherever the game would open the vanilla title screen. */
@Mixin(Minecraft.class)
public abstract class MinecraftMixin {
	@Inject(method = "setScreen", at = @At("HEAD"), cancellable = true)
	private void mikraze$homeScreen(Screen screen, CallbackInfo ci) {
		Minecraft mc = (Minecraft) (Object) this;
		Screen replacement = TitleGate.replace(mc, screen);
		if (replacement != null) {
			ci.cancel();
			mc.setScreen(replacement);
		}
	}
}
