package dev.mikraze.hud;

import com.mojang.blaze3d.platform.InputConstants;
import dev.mikraze.hud.gui.MikrazeScreen;
import dev.mikraze.hud.module.HudModule;
import dev.mikraze.hud.module.Module;
import dev.mikraze.hud.module.Modules;
import dev.mikraze.hud.util.Config;
import net.fabricmc.api.ClientModInitializer;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.fabricmc.fabric.api.client.keybinding.v1.KeyBindingHelper;
import net.fabricmc.fabric.api.client.rendering.v1.hud.HudElementRegistry;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.resources.Identifier;
import org.lwjgl.glfw.GLFW;

public class MikrazeHud implements ClientModInitializer {
	public static final KeyMapping.Category CATEGORY = KeyMapping.Category.register(Identifier.fromNamespaceAndPath("mikraze", "main"));
	public static final KeyMapping MENU_KEY = new KeyMapping("key.mikraze.menu", InputConstants.Type.KEYSYM, GLFW.GLFW_KEY_RIGHT_SHIFT, CATEGORY);
	public static final KeyMapping ZOOM_KEY = new KeyMapping("key.mikraze.zoom", InputConstants.Type.KEYSYM, GLFW.GLFW_KEY_C, CATEGORY);

	@Override
	public void onInitializeClient() {
		Config.load();
		ReplayOpener.register();
		KeyBindingHelper.registerKeyBinding(MENU_KEY);
		KeyBindingHelper.registerKeyBinding(ZOOM_KEY);

		ClientTickEvents.END_CLIENT_TICK.register(mc -> {
			while (MENU_KEY.consumeClick()) {
				if (mc.screen == null) mc.setScreen(new MikrazeScreen());
			}
			for (Module m : Modules.ALL) if (m.enabled) m.tick();
		});

		HudElementRegistry.addLast(Identifier.fromNamespaceAndPath("mikraze", "hud"), (g, delta) -> renderHud(g));
	}

	private static void renderHud(GuiGraphics g) {
		Minecraft mc = Minecraft.getInstance();
		if (mc.player == null || mc.options.hideGui || mc.screen instanceof dev.mikraze.hud.gui.HudEditorScreen) return;
		int w = g.guiWidth(), h = g.guiHeight();
		for (HudModule m : Modules.hud()) {
			if (!m.enabled || !m.visible()) continue;
			g.pose().pushMatrix();
			g.pose().translate(m.screenX(w), m.screenY(h));
			g.pose().scale((float) m.scale, (float) m.scale);
			m.render(g, false);
			g.pose().popMatrix();
		}
	}
}
