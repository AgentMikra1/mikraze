package dev.mikraze.hud;

import dev.mikraze.hud.gui.MikrazeTitleScreen;
import dev.mikraze.hud.module.Modules;
import net.fabricmc.fabric.api.client.screen.v1.ScreenEvents;
import net.fabricmc.fabric.api.client.screen.v1.Screens;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.network.chat.Component;

/** Decides when the vanilla title screen is swapped for the Mikraze home screen. */
public final class TitleGate {
	private TitleGate() {}
	/** The vanilla title screen the player chose with "Classic menu"; let that one through. */
	private static TitleScreen allowed;

	/** Called from Minecraft.setScreen: returns the screen to show instead, or null to keep it. */
	public static Screen replace(Minecraft mc, Screen screen) {
		if (!Modules.TITLE_MENU.enabled || mc.isDemo()) return null;
		boolean title = screen == null ? mc.level == null
			: screen.getClass() == TitleScreen.class && screen != allowed;
		return title ? new MikrazeTitleScreen() : null;
	}

	public static TitleScreen vanilla() {
		allowed = new TitleScreen();
		return allowed;
	}

	/** A small button on the vanilla title screen to get back to Mikraze's. */
	public static void register() {
		ScreenEvents.AFTER_INIT.register((mc, screen, w, h) -> {
			if (screen.getClass() != TitleScreen.class || !Modules.TITLE_MENU.enabled) return;
			Screens.getButtons(screen).add(Button.builder(Component.literal("Mikraze menu"), b -> {
				allowed = null;
				mc.setScreen(new MikrazeTitleScreen());
			}).bounds(4, 4, 90, 20).build());
		});
	}
}
