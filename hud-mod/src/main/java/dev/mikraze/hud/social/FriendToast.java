package dev.mikraze.hud.social;

import dev.mikraze.hud.util.Theme;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.PlayerFaceRenderer;
import net.minecraft.client.gui.components.toasts.Toast;
import net.minecraft.client.gui.components.toasts.ToastManager;

/** A Mikraze-styled pop-up (top right) for friend messages, requests and invites. */
public class FriendToast implements Toast {
	private static final long SHOW_MS = 5500;
	private final String uuid, name, title, text;
	private Visibility visibility = Visibility.SHOW;

	private FriendToast(String uuid, String name, String title, String text) {
		this.uuid = uuid;
		this.name = name;
		this.title = title;
		this.text = text == null ? "" : text;
	}

	public static void show(String uuid, String name, String title, String text) {
		Minecraft.getInstance().getToastManager().addToast(new FriendToast(uuid, name, title, text));
	}

	public static void info(String title, String text) {
		if (text == null || text.isEmpty()) return;
		show(null, null, title, text);
	}

	@Override public Visibility getWantedVisibility() { return visibility; }

	@Override public void update(ToastManager manager, long time) {
		if (time >= SHOW_MS * manager.getNotificationDisplayTimeMultiplier()) visibility = Visibility.HIDE;
	}

	@Override public int width() { return 180; }

	@Override public void render(GuiGraphics g, Font font, long time) {
		int w = width(), h = height();
		Theme.rect(g, 0, 0, w, h, 0xF0140A0E, 6);
		Theme.fireOutline(g, 0, 0, w, h, Theme.time() * 0.2f, 0.9f);
		int tx = 8;
		if (uuid != null) {
			PlayerFaceRenderer.draw(g, Heads.skin(uuid, name), 7, 7, 18);
			tx = 31;
		} else {
			Theme.logo(g, 9, 10, 2, 1f);
			tx = 28;
		}
		g.drawString(font, font.plainSubstrByWidth(title, w - tx - 6), tx, 7, Theme.GOLD, false);
		String body = font.width(text) <= w - tx - 6 ? text : font.plainSubstrByWidth(text, w - tx - 12) + "…";
		g.drawString(font, body, tx, 19, Theme.TEXT, false);
	}
}
