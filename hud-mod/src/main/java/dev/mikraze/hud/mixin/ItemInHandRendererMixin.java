package dev.mikraze.hud.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import dev.mikraze.hud.module.Modules;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.renderer.ItemInHandRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(ItemInHandRenderer.class)
public class ItemInHandRendererMixin {
	@Unique private boolean mikraze$shieldPushed;

	/** Low Shield: draw the shield lower in first person. */
	@Inject(method = "renderArmWithItem", at = @At("HEAD"))
	private void mikraze$lowShield(AbstractClientPlayer player, float partial, float pitch, InteractionHand hand, float swing, ItemStack stack,
			float equip, PoseStack pose, SubmitNodeCollector out, int light, CallbackInfo ci) {
		mikraze$shieldPushed = Modules.LOW_SHIELD.enabled && stack.is(Items.SHIELD);
		if (mikraze$shieldPushed) {
			pose.pushPose();
			pose.translate(0f, (float) (-Modules.LOW_SHIELD.amount.get() / 100.0), 0f);
		}
	}

	@Inject(method = "renderArmWithItem", at = @At("RETURN"))
	private void mikraze$lowShieldEnd(AbstractClientPlayer player, float partial, float pitch, InteractionHand hand, float swing, ItemStack stack,
			float equip, PoseStack pose, SubmitNodeCollector out, int light, CallbackInfo ci) {
		if (mikraze$shieldPushed) {
			pose.popPose();
			mikraze$shieldPushed = false;
		}
	}
}
