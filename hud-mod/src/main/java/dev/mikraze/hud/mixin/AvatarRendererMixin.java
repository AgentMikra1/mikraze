package dev.mikraze.hud.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.math.Axis;
import dev.mikraze.hud.cosmetics.Capes;
import dev.mikraze.hud.cosmetics.Catalog;
import dev.mikraze.hud.cosmetics.CosmeticLayer;
import dev.mikraze.hud.cosmetics.Emotes;
import dev.mikraze.hud.cosmetics.Slot;
import dev.mikraze.hud.cosmetics.Wardrobe;
import java.util.UUID;
import net.minecraft.client.renderer.entity.player.AvatarRenderer;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.Style;
import net.minecraft.network.chat.TextColor;
import net.minecraft.world.entity.Avatar;
import net.minecraft.world.entity.player.PlayerSkin;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Mikraze capes and nametag badges, and whole-body emote moves (spin, sit, bow). */
@Mixin(AvatarRenderer.class)
public abstract class AvatarRendererMixin {
	@Inject(method = "extractRenderState(Lnet/minecraft/world/entity/Avatar;Lnet/minecraft/client/renderer/entity/state/AvatarRenderState;F)V", at = @At("TAIL"))
	private void mikraze$cosmetics(Avatar entity, AvatarRenderState state, float delta, CallbackInfo ci) {
		UUID id = entity.getUUID();
		Catalog.Item cape = Wardrobe.item(id, Slot.CAPE);
		if (cape != null) {
			var tex = Capes.texture(cape);
			PlayerSkin s = state.skin;
			state.skin = new PlayerSkin(s.body(), tex, tex, s.model(), s.secure());
			state.showCape = true;
		}
		Catalog.Item badge = Wardrobe.item(id, Slot.BADGE);
		if (badge != null && state.nameTag != null) {
			state.nameTag = Component.literal(badge.symbol() + " ").withStyle(Style.EMPTY.withColor(TextColor.fromRgb(badge.color() & 0xFFFFFF)))
				.append(state.nameTag);
		}
	}

	@Inject(method = "setupRotations(Lnet/minecraft/client/renderer/entity/state/AvatarRenderState;Lcom/mojang/blaze3d/vertex/PoseStack;FF)V", at = @At("TAIL"))
	private void mikraze$emoteBody(AvatarRenderState state, PoseStack ps, float bodyRot, float scale, CallbackInfo ci) {
		Emotes.Frame f = Emotes.frame(CosmeticLayer.uuidOf(state));
		if (f == null) return;
		if (f.spin != 0) ps.mulPose(Axis.YP.rotationDegrees(f.spin * f.blend));
		if (f.lift != 0) ps.translate(0, f.lift * f.blend, 0);
		if (f.lean != 0) ps.mulPose(Axis.XP.rotationDegrees(f.lean * f.blend));
	}
}
