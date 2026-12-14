package dev.mikraze.hud.mixin;

import dev.mikraze.hud.module.Modules;
import net.minecraft.client.gui.Gui;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.resources.Identifier;
import net.minecraft.world.entity.Entity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Gui.class)
public class GuiMixin {
	/** Clean Overlays: pumpkin blur and powder snow frost. */
	@Inject(method = "renderTextureOverlay", at = @At("HEAD"), cancellable = true)
	private void mikraze$overlay(GuiGraphics g, Identifier tex, float alpha, CallbackInfo ci) {
		var co = Modules.CLEAN_OVERLAYS;
		if (!co.enabled) return;
		String p = tex.getPath();
		if (co.pumpkin.get() && p.contains("pumpkinblur") || co.snow.get() && p.contains("powder_snow")) ci.cancel();
	}

	@Inject(method = "renderVignette", at = @At("HEAD"), cancellable = true)
	private void mikraze$vignette(GuiGraphics g, Entity e, CallbackInfo ci) {
		if (Modules.CLEAN_OVERLAYS.enabled && Modules.CLEAN_OVERLAYS.vignette.get()) ci.cancel();
	}

	@Inject(method = "renderPortalOverlay", at = @At("HEAD"), cancellable = true)
	private void mikraze$portal(GuiGraphics g, float f, CallbackInfo ci) {
		if (Modules.CLEAN_OVERLAYS.enabled && Modules.CLEAN_OVERLAYS.portal.get()) ci.cancel();
	}
}
