package dev.mikraze.hud.mixin;

import dev.mikraze.hud.shaders.MikrazeShaders;
import net.minecraft.client.DeltaTracker;
import net.minecraft.client.renderer.GameRenderer;
import org.joml.Matrix4f;
import org.joml.Vector4f;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyArg;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Mikraze Shaders: grabs the camera's matrices and fog colour, and runs the effects at the right moments. */
@Mixin(GameRenderer.class)
public abstract class GameRendererShadersMixin {
	private static final String LEVEL = "Lnet/minecraft/client/renderer/LevelRenderer;renderLevel(Lcom/mojang/blaze3d/resource/GraphicsResourceAllocator;Lnet/minecraft/client/DeltaTracker;ZLnet/minecraft/client/Camera;Lorg/joml/Matrix4f;Lorg/joml/Matrix4f;Lorg/joml/Matrix4f;Lcom/mojang/blaze3d/buffers/GpuBufferSlice;Lorg/joml/Vector4f;Z)V";

	@ModifyArg(method = "renderLevel", at = @At(value = "INVOKE", target = LEVEL), index = 4)
	private Matrix4f mikraze$view(Matrix4f m) { MikrazeShaders.captureView(m); return m; }

	@ModifyArg(method = "renderLevel", at = @At(value = "INVOKE", target = LEVEL), index = 5)
	private Matrix4f mikraze$proj(Matrix4f m) { MikrazeShaders.captureProjection(m); return m; }

	@ModifyArg(method = "renderLevel", at = @At(value = "INVOKE", target = LEVEL), index = 8)
	private Vector4f mikraze$fog(Vector4f c) { MikrazeShaders.captureFog(c); return c; }

	@Inject(method = "renderLevel", at = @At(value = "INVOKE", target = LEVEL, shift = At.Shift.AFTER))
	private void mikraze$world(DeltaTracker delta, CallbackInfo ci) {
		MikrazeShaders.world(delta.getGameTimeDeltaPartialTick(true));
	}

	@Inject(method = "render", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/renderer/GameRenderer;renderLevel(Lnet/minecraft/client/DeltaTracker;)V", shift = At.Shift.AFTER))
	private void mikraze$finish(DeltaTracker delta, boolean b, CallbackInfo ci) {
		MikrazeShaders.finish();
	}
}
