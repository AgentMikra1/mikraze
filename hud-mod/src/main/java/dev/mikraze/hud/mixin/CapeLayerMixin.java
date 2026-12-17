package dev.mikraze.hud.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import dev.mikraze.hud.cosmetics.WavyCapes;
import net.minecraft.client.model.player.PlayerModel;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.layers.CapeLayer;
import net.minecraft.client.renderer.entity.layers.RenderLayer;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.client.resources.model.EquipmentClientInfo;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Wavy and HD capes instead of the stiff board. */
@Mixin(CapeLayer.class)
public abstract class CapeLayerMixin {
	@Shadow private boolean hasLayer(ItemStack stack, EquipmentClientInfo.LayerType type) { throw new AssertionError(); }

	@Inject(method = "submit(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;ILnet/minecraft/client/renderer/entity/state/AvatarRenderState;FF)V", at = @At("HEAD"), cancellable = true)
	private void mikraze$wavy(PoseStack ps, SubmitNodeCollector nodes, int light, AvatarRenderState st, float yRot, float xRot, CallbackInfo ci) {
		if (st.isInvisible || !st.showCape || st.skin.cape() == null || hasLayer(st.chestEquipment, EquipmentClientInfo.LayerType.WINGS)) return;
		PlayerModel model = (PlayerModel) ((RenderLayer<?, ?>) (Object) this).getParentModel();
		if (WavyCapes.submit(ps, nodes, light, st, model, hasLayer(st.chestEquipment, EquipmentClientInfo.LayerType.HUMANOID))) ci.cancel();
	}
}
