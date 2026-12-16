package dev.mikraze.hud;

import com.mojang.blaze3d.platform.InputConstants;
import dev.mikraze.hud.gui.MikrazeScreen;
import dev.mikraze.hud.module.CombatTracker;
import dev.mikraze.hud.module.HudModule;
import dev.mikraze.hud.module.Module;
import dev.mikraze.hud.module.Modules;
import dev.mikraze.hud.util.Config;
import net.fabricmc.api.ClientModInitializer;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.fabricmc.fabric.api.client.keybinding.v1.KeyBindingHelper;
import net.fabricmc.fabric.api.client.rendering.v1.hud.HudElementRegistry;
import net.fabricmc.fabric.api.client.rendering.v1.hud.VanillaHudElements;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.resources.Identifier;
import org.lwjgl.glfw.GLFW;

public class MikrazeHud implements ClientModInitializer {
	public static final KeyMapping.Category CATEGORY = KeyMapping.Category.register(Identifier.fromNamespaceAndPath("mikraze", "main"));
	public static final KeyMapping MENU_KEY = new KeyMapping("key.mikraze.menu", InputConstants.Type.KEYSYM, GLFW.GLFW_KEY_RIGHT_SHIFT, CATEGORY);
	public static final KeyMapping ZOOM_KEY = new KeyMapping("key.mikraze.zoom", InputConstants.Type.KEYSYM, GLFW.GLFW_KEY_C, CATEGORY);
	public static final KeyMapping FREELOOK_KEY = new KeyMapping("key.mikraze.freelook", InputConstants.Type.KEYSYM, GLFW.GLFW_KEY_LEFT_ALT, CATEGORY);
	public static final KeyMapping EMOTE_KEY = new KeyMapping("key.mikraze.emotes", InputConstants.Type.KEYSYM, GLFW.GLFW_KEY_B, CATEGORY);
	public static final KeyMapping FRIENDS_KEY = new KeyMapping("key.mikraze.friends", InputConstants.Type.KEYSYM, GLFW.GLFW_KEY_O, CATEGORY);
	public static final KeyMapping COSMETICS_KEY = new KeyMapping("key.mikraze.cosmetics", InputConstants.Type.KEYSYM, GLFW.GLFW_KEY_UNKNOWN, CATEGORY);

	private static boolean menuWasDown;

	@Override
	public void onInitializeClient() {
		Config.load();
		ReplayOpener.register();
		TitleGate.register();
		dev.mikraze.hud.util.Recent.register();
		CombatTracker.register();
		KeyBindingHelper.registerKeyBinding(MENU_KEY);
		KeyBindingHelper.registerKeyBinding(ZOOM_KEY);
		KeyBindingHelper.registerKeyBinding(FREELOOK_KEY);
		KeyBindingHelper.registerKeyBinding(EMOTE_KEY);
		KeyBindingHelper.registerKeyBinding(COSMETICS_KEY);
		KeyBindingHelper.registerKeyBinding(FRIENDS_KEY);
		dev.mikraze.hud.social.Social.register();
		dev.mikraze.hud.cosmetics.Wardrobe.load();
		dev.mikraze.hud.cosmetics.CosmeticsNet.register();
		dev.mikraze.hud.cosmetics.Emotes.register();
		dev.mikraze.hud.cosmetics.Effects.register();
		net.fabricmc.fabric.api.client.rendering.v1.LivingEntityFeatureRendererRegistrationCallback.EVENT.register((type, renderer, helper, ctx) -> {
			if (renderer instanceof net.minecraft.client.renderer.entity.player.AvatarRenderer<?> avatar)
				helper.register(new dev.mikraze.hud.cosmetics.CosmeticLayer(avatar));
		});

		ClientTickEvents.START_CLIENT_TICK.register(mc -> {
			for (Module m : Modules.ALL) if (m.enabled) m.preTick();
		});
		ClientTickEvents.END_CLIENT_TICK.register(mc -> {
			boolean opened = false;
			while (MENU_KEY.consumeClick()) {
				if (mc.screen == null) { mc.setScreen(new MikrazeScreen()); opened = true; }
			}
			// Some mods (e.g. OneConfig) swallow key events: also look at the physical key.
			boolean down = menuKeyPhysicallyDown(mc);
			if (down && !menuWasDown && !opened && mc.screen == null && mc.player != null) mc.setScreen(new MikrazeScreen());
			menuWasDown = down;

			while (EMOTE_KEY.consumeClick()) {
				if (mc.screen == null && mc.player != null) mc.setScreen(new dev.mikraze.hud.gui.EmoteWheelScreen());
			}
			while (FRIENDS_KEY.consumeClick()) {
				if (mc.screen == null) mc.setScreen(new dev.mikraze.hud.gui.FriendsScreen(null));
			}
			while (COSMETICS_KEY.consumeClick()) {
				if (mc.screen == null) mc.setScreen(new dev.mikraze.hud.gui.WardrobeScreen(null));
			}
			CombatTracker.tick();
			for (Module m : Modules.ALL) if (m.enabled) m.tick();
		});

		// Under the tab list, so holding Tab still shows everyone.
		HudElementRegistry.attachElementBefore(VanillaHudElements.PLAYER_LIST, Identifier.fromNamespaceAndPath("mikraze", "hud"), (g, delta) -> renderHud(g));

		// Custom crosshair, scoreboard size and hiding the vanilla effect icons.
		HudElementRegistry.replaceElement(VanillaHudElements.CROSSHAIR, vanilla -> (g, dt) -> {
			if (!Modules.CROSSHAIR.render(g)) vanilla.render(g, dt);
		});
		HudElementRegistry.replaceElement(VanillaHudElements.SCOREBOARD, vanilla -> (g, dt) -> {
			var sb = Modules.SCOREBOARD;
			if (!sb.enabled) { vanilla.render(g, dt); return; }
			if (sb.hide.get()) return;
			float s = (float) (sb.scale.get() / 100.0);
			g.pose().pushMatrix();
			g.pose().translate(g.guiWidth(), g.guiHeight() / 2f);
			g.pose().scale(s, s);
			g.pose().translate(-g.guiWidth(), -g.guiHeight() / 2f);
			vanilla.render(g, dt);
			g.pose().popMatrix();
		});
		HudElementRegistry.replaceElement(VanillaHudElements.STATUS_EFFECTS, vanilla -> (g, dt) -> {
			if (Modules.POTIONS.enabled && Modules.POTIONS.hideVanilla.get()) return;
			vanilla.render(g, dt);
		});
	}

	private static boolean menuKeyPhysicallyDown(Minecraft mc) {
		InputConstants.Key k = KeyBindingHelper.getBoundKeyOf(MENU_KEY);
		if (k.getType() != InputConstants.Type.KEYSYM || k.getValue() < 0) return false;
		return InputConstants.isKeyDown(mc.getWindow(), k.getValue());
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
