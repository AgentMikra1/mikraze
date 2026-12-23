package dev.mikraze.hud.shaders;

import dev.mikraze.hud.module.Category;
import dev.mikraze.hud.module.Module;
import dev.mikraze.hud.setting.ChoiceSetting;
import dev.mikraze.hud.setting.SliderSetting;
import java.util.List;

/** Mikraze Shaders: bloom, haze, sun rays, ambient occlusion and colour grading. Works on Vulkan and OpenGL. */
public class ShadersModule extends Module {
	public final ChoiceSetting style = add(new ChoiceSetting("style", "Style", "Mikraze", List.of("Mikraze", "Vibrant", "Natural", "Cinematic")));
	public final SliderSetting bloom = add(new SliderSetting("bloom", "Bloom", 1.0, 0, 2, 0.1, "x"));
	public final SliderSetting ao = add(new SliderSetting("ao", "Ambient occlusion", 1.0, 0, 2, 0.1, "x"));
	public final SliderSetting haze = add(new SliderSetting("haze", "Distance haze", 1.0, 0, 2, 0.1, "x"));
	public final SliderSetting rays = add(new SliderSetting("rays", "Sun rays", 1.0, 0, 2, 0.1, "x"));
	public final SliderSetting sharpen = add(new SliderSetting("sharpen", "Sharpen", 0.5, 0, 1, 0.1, ""));
	public final SliderSetting vignette = add(new SliderSetting("vignette", "Vignette", 1.0, 0, 2, 0.1, "x"));
	public final SliderSetting brightness = add(new SliderSetting("brightness", "Brightness", 1.0, 0.5, 1.5, 0.05, "x"));
	public final SliderSetting saturation = add(new SliderSetting("saturation", "Colour", 1.0, 0, 2, 0.1, "x"));
	public final ChoiceSetting quality = add(new ChoiceSetting("quality", "Quality", "High", List.of("Fast", "High")));

	public ShadersModule() {
		super("shaders", "Mikraze Shaders", "Bloom, sun rays, haze, soft shadows in corners and colour styles. Runs on Vulkan", Category.SHADERS, false);
	}

	@Override public String keywords() { return "shader shaders bloom glow sun rays god rays fog haze ambient occlusion ssao colour color grading vulkan graphics"; }

	/** The look of each style: exposure, contrast, saturation, warmth, teal/orange, vignette, bloom, haze. */
	record Look(float exposure, float contrast, float saturation, float warmth, float split, float vignette, float bloom, float haze) {}

	Look look() {
		return switch (style.get()) {
			case "Vibrant" -> new Look(1.04f, 1.10f, 1.28f, 0.25f, 0.35f, 0.18f, 1.15f, 0.9f);
			case "Natural" -> new Look(1.0f, 1.03f, 1.06f, 0.1f, 0.0f, 0.10f, 0.7f, 0.8f);
			case "Cinematic" -> new Look(0.98f, 1.14f, 0.95f, 0.15f, 1.0f, 0.38f, 0.9f, 1.15f);
			default -> new Look(1.03f, 1.08f, 1.18f, 0.55f, 0.45f, 0.22f, 1.0f, 1.0f); // Mikraze: warm, punchy amber
		};
	}
}
