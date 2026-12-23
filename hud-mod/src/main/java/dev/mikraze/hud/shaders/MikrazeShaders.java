package dev.mikraze.hud.shaders;

import com.mojang.blaze3d.buffers.GpuBuffer;
import com.mojang.blaze3d.buffers.Std140Builder;
import com.mojang.blaze3d.pipeline.RenderPipeline;
import com.mojang.blaze3d.pipeline.RenderTarget;
import com.mojang.blaze3d.shaders.UniformType;
import com.mojang.blaze3d.systems.CommandEncoder;
import com.mojang.blaze3d.systems.GpuDevice;
import com.mojang.blaze3d.systems.RenderPass;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.blaze3d.textures.FilterMode;
import com.mojang.blaze3d.textures.GpuTexture;
import com.mojang.blaze3d.textures.GpuTextureView;
import com.mojang.blaze3d.textures.TextureFormat;
import dev.mikraze.hud.module.Modules;
import java.util.ArrayList;
import java.util.List;
import java.util.OptionalInt;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Camera;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.MappableRingBuffer;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.resources.Identifier;
import net.minecraft.world.attribute.EnvironmentAttributes;
import net.minecraft.world.level.material.FogType;
import org.joml.Matrix4f;
import org.joml.Vector4f;

/**
 * Mikraze Shaders. Everything goes through Minecraft's own graphics layer (RenderPipeline, RenderPass),
 * which Polydium translates to Vulkan, so the same effects run on Vulkan and on OpenGL.
 *
 * Two moments in each frame:
 *  1. world(): right after the world is drawn, while its depth is still there (it's cleared before your hand).
 *     Ambient occlusion and haze go into the picture; sun rays are worked out for later.
 *  2. finish(): after your hand, before the HUD: bloom, sun rays, colour grading, sharpening, vignette.
 */
public final class MikrazeShaders {
	private MikrazeShaders() {}

	// ---------------------------------------------------------------- what the game told us this frame

	private static final Matrix4f PROJ = new Matrix4f(), VIEW = new Matrix4f();
	private static final Vector4f FOG = new Vector4f(0.7f, 0.8f, 1f, 1f);

	public static void captureProjection(Matrix4f m) { PROJ.set(m); }
	public static void captureView(Matrix4f m) { VIEW.set(m); }
	public static void captureFog(Vector4f c) { FOG.set(c); }

	// ---------------------------------------------------------------- pipelines

	private static RenderPipeline pipe(String name, String... samplers) { return pipeDef(name, name, null, samplers); }

	private static RenderPipeline pipeDef(String id, String shader, String define, String... samplers) {
		RenderPipeline.Builder b = RenderPipeline.builder(RenderPipelines.POST_PROCESSING_SNIPPET)
			.withLocation(Identifier.fromNamespaceAndPath("mikraze", "pipeline/" + id))
			.withVertexShader(Identifier.withDefaultNamespace("core/screenquad"))
			.withFragmentShader(Identifier.fromNamespaceAndPath("mikraze", "post/" + shader))
			.withUniform("MikrazeFx", UniformType.UNIFORM_BUFFER);
		if (define != null) b.withShaderDefine(define);
		for (String s : samplers) b.withSampler(s + "Sampler");
		return b.build();
	}

	private static final RenderPipeline AO = pipe("fx_ao", "Depth");
	private static final RenderPipeline AO_BLUR_H = pipeDef("fx_aoblur_h", "fx_aoblur", "HORIZONTAL", "In", "Depth");
	private static final RenderPipeline AO_BLUR_V = pipeDef("fx_aoblur_v", "fx_aoblur", null, "In", "Depth");
	private static final RenderPipeline RAYS = pipe("fx_rays", "Scene", "Depth");
	private static final RenderPipeline WORLD = pipe("fx_world", "Scene", "Depth", "Ao");
	private static final RenderPipeline BRIGHT = pipe("fx_bright", "In");
	private static final RenderPipeline DOWN = pipe("fx_down", "In");
	private static final RenderPipeline BLUR_H = pipeDef("fx_blur_h", "fx_blur", "HORIZONTAL", "In");
	private static final RenderPipeline BLUR_V = pipeDef("fx_blur_v", "fx_blur", null, "In");
	private static final RenderPipeline FINAL = pipe("fx_final", "Scene", "Bloom", "BloomWide", "Rays");

	// ---------------------------------------------------------------- textures (remade when the window size changes)

	private static int w, h;
	private static final List<GpuTexture> TEXTURES = new ArrayList<>();
	private static GpuTexture scene;
	private static GpuTextureView sceneV, aoA, aoB, raysV, bloomA, bloomB, wideA, wideB;
	private static MappableRingBuffer ubo;
	private static boolean raysReady, failed;

	private static GpuTextureView tex(String name, int tw, int th) {
		GpuDevice dev = RenderSystem.getDevice();
		GpuTexture t = dev.createTexture(() -> "Mikraze " + name, GpuTexture.USAGE_TEXTURE_BINDING | GpuTexture.USAGE_RENDER_ATTACHMENT | GpuTexture.USAGE_COPY_DST,
			TextureFormat.RGBA8, Math.max(1, tw), Math.max(1, th), 1, 1);
		TEXTURES.add(t);
		if (name.equals("scene")) scene = t;
		return dev.createTextureView(t);
	}

	private static void ensure(int ww, int wh) {
		if (ww == w && wh == h && ubo != null) return;
		release();
		w = ww;
		h = wh;
		boolean fast = Modules.SHADERS.quality.get().equals("Fast");
		int ao = fast ? 3 : 2;
		sceneV = tex("scene", w, h);
		aoA = tex("ao a", w / ao, h / ao);
		aoB = tex("ao b", w / ao, h / ao);
		raysV = tex("rays", w / 2, h / 2);
		bloomA = tex("bloom a", w / 4, h / 4);
		bloomB = tex("bloom b", w / 4, h / 4);
		wideA = tex("bloom wide a", w / 16, h / 16);
		wideB = tex("bloom wide b", w / 16, h / 16);
		ubo = new MappableRingBuffer(() -> "Mikraze Fx", GpuBuffer.USAGE_UNIFORM | GpuBuffer.USAGE_MAP_WRITE, UBO_SIZE);
	}

	/** Frees the textures (window resized, quality changed, or the game closing). */
	public static void release() {
		for (GpuTexture t : TEXTURES) t.close();
		TEXTURES.clear();
		if (ubo != null) ubo.close();
		ubo = null;
		w = h = 0;
	}

	private static String lastQuality = "";

	// ---------------------------------------------------------------- uniforms

	private static final int UBO_SIZE = 64 * 2 + 16 * 7;

	private static void writeUniforms(Minecraft mc, float partial) {
		ShadersModule s = Modules.SHADERS;
		ShadersModule.Look look = s.look();
		Camera cam = mc.gameRenderer.getMainCamera();
		Matrix4f inv = new Matrix4f(PROJ).invert();

		// Where the sun is on screen (the sky draws it straight up, turned by the time of day).
		float sunX = 0.5f, sunY = 0.5f, front = 0, height = 0, day = 0;
		boolean sky = mc.level.dimensionType().hasSkyLight() && !mc.level.dimensionType().hasCeiling();
		if (sky) {
			float a = cam.attributeProbe().getValue(EnvironmentAttributes.SUN_ANGLE, partial) * (float) (Math.PI / 180.0);
			Vector4f dir = new Vector4f((float) -Math.sin(a), (float) Math.cos(a), 0, 0);
			height = dir.y;
			day = Math.max(0, Math.min(1, height * 4 + 0.15f));
			VIEW.transform(dir);
			Vector4f clip = new Vector4f(dir.x, dir.y, dir.z, 0);
			PROJ.transform(clip);
			if (clip.w > 0) {
				sunX = clip.x / clip.w * 0.5f + 0.5f;
				sunY = clip.y / clip.w * 0.5f + 0.5f;
				front = Math.abs(sunX - 0.5f) < 1.2f && Math.abs(sunY - 0.5f) < 1.2f ? 1 : 0;
			}
		}
		FogType fluid = cam.getFluidInCamera();
		float under = fluid == FogType.WATER || fluid == FogType.LAVA || fluid == FogType.POWDER_SNOW ? 1 : 0;
		float rain = mc.level.getRainLevel(partial);
		float rd = mc.gameRenderer.getRenderDistance();
		float t = (System.nanoTime() / 1_000_000L % 3_600_000L) / 1000f;

		CommandEncoder ce = RenderSystem.getDevice().createCommandEncoder();
		try (GpuBuffer.MappedView view = ce.mapBuffer(ubo.currentBuffer(), false, true)) {
			Std140Builder b = Std140Builder.intoBuffer(view.data());
			b.putMat4f(PROJ);
			b.putMat4f(inv);
			b.putVec4(w, h, 1f / w, 1f / h);
			b.putVec4(sunX, sunY, front, height);
			b.putVec4(FOG.x, FOG.y, FOG.z, rd);
			b.putVec4((float) (s.ao.get() * 0.85), (float) (s.haze.get() * look.haze()) * (under > 0 ? 0 : 1), (float) (s.rays.get() * 0.9) * (sky ? 1 : 0),
				(float) (s.bloom.get() * 0.55 * look.bloom()));
			b.putVec4((float) (double) s.sharpen.get(), (float) (s.vignette.get() * look.vignette()), (float) (s.brightness.get() * look.exposure()),
				(float) (s.saturation.get() * look.saturation()));
			b.putVec4(look.contrast(), look.warmth(), look.split(), t);
			b.putVec4(day, under, rain, sky ? 1 : 0);
		}
	}

	// ---------------------------------------------------------------- running passes

	private static void pass(String name, RenderPipeline p, GpuTextureView out, Object... inputs) {
		CommandEncoder ce = RenderSystem.getDevice().createCommandEncoder();
		try (RenderPass rp = ce.createRenderPass(() -> "Mikraze " + name, out, OptionalInt.empty())) {
			rp.setPipeline(p);
			rp.setUniform("MikrazeFx", ubo.currentBuffer());
			for (int i = 0; i < inputs.length; i += 2)
				rp.bindTexture(inputs[i] + "Sampler", (GpuTextureView) inputs[i + 1], RenderSystem.getSamplerCache().getClampToEdge(FilterMode.LINEAR));
			rp.draw(0, 3);
		}
	}

	private static void copyMainToScene(RenderTarget main) {
		RenderSystem.getDevice().createCommandEncoder().copyTextureToTexture(main.getColorTexture(), scene, 0, 0, 0, 0, 0, w, h);
	}

	/** Shaders are on, nothing else is drawing shaders, and we're in a world. */
	private static boolean active(Minecraft mc) {
		if (failed || !Modules.SHADERS.enabled || mc.level == null) return false;
		if (irisShaders()) return false;
		return true;
	}

	private static Boolean irisLoaded;

	/** An Iris shader pack is in use: it draws everything, so stay out of the way. */
	private static boolean irisShaders() {
		if (irisLoaded == null) irisLoaded = FabricLoader.getInstance().isModLoaded("iris");
		if (!irisLoaded) return false;
		try {
			Class<?> api = Class.forName("net.irisshaders.iris.api.v0.IrisApi");
			Object inst = api.getMethod("getInstance").invoke(null);
			return (boolean) api.getMethod("isShaderPackInUse").invoke(inst);
		} catch (Throwable e) {
			return false;
		}
	}

	/** Stage 1: the world is drawn, your hand isn't yet. */
	public static void world(float partial) {
		Minecraft mc = Minecraft.getInstance();
		raysReady = false;
		if (!active(mc)) return;
		try {
			RenderTarget main = mc.getMainRenderTarget();
			String q = Modules.SHADERS.quality.get();
			if (!q.equals(lastQuality)) { lastQuality = q; release(); }
			ensure(main.width, main.height);
			writeUniforms(mc, partial);
			GpuTextureView depth = main.getDepthTextureView();
			if (Modules.SHADERS.ao.get() > 0) {
				pass("ao", AO, aoA, "Depth", depth);
				pass("ao blur 1", AO_BLUR_H, aoB, "In", aoA, "Depth", depth);
				pass("ao blur 2", AO_BLUR_V, aoA, "In", aoB, "Depth", depth);
			} else {
				RenderSystem.getDevice().createCommandEncoder().clearColorTexture(aoA.texture(), 0xFFFFFFFF);
			}
			copyMainToScene(main);
			if (Modules.SHADERS.rays.get() > 0) {
				pass("sun rays", RAYS, raysV, "Scene", sceneV, "Depth", depth);
				raysReady = true;
			}
			pass("world", WORLD, main.getColorTextureView(), "Scene", sceneV, "Depth", depth, "Ao", aoA);
		} catch (Throwable e) {
			fail(e);
		}
	}

	/** Stage 2: everything 3D is drawn (hand too); the HUD comes next. */
	public static void finish() {
		Minecraft mc = Minecraft.getInstance();
		if (!active(mc) || ubo == null) return;
		try {
			RenderTarget main = mc.getMainRenderTarget();
			if (main.width != w || main.height != h) return; // resized mid-frame: next frame
			if (!raysReady) RenderSystem.getDevice().createCommandEncoder().clearColorTexture(raysV.texture(), 0xFF000000);
			copyMainToScene(main);
			pass("bloom bright", BRIGHT, bloomA, "In", sceneV);
			pass("bloom blur 1", BLUR_H, bloomB, "In", bloomA);
			pass("bloom blur 2", BLUR_V, bloomA, "In", bloomB);
			pass("bloom down", DOWN, wideA, "In", bloomA);
			pass("bloom wide 1", BLUR_H, wideB, "In", wideA);
			pass("bloom wide 2", BLUR_V, wideA, "In", wideB);
			pass("final", FINAL, main.getColorTextureView(), "Scene", sceneV, "Bloom", bloomA, "BloomWide", wideA, "Rays", raysV);
			ubo.rotate();
		} catch (Throwable e) {
			fail(e);
		}
	}

	private static void fail(Throwable e) {
		failed = true;
		System.err.println("[Mikraze] Shaders switched off after an error: " + e);
		e.printStackTrace();
		try { release(); } catch (Throwable ignored) {}
	}
}
