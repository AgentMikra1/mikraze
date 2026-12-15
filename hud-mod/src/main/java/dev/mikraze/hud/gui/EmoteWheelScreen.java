package dev.mikraze.hud.gui;

import com.mojang.blaze3d.platform.InputConstants;
import dev.mikraze.hud.MikrazeHud;
import dev.mikraze.hud.cosmetics.Emotes;
import dev.mikraze.hud.cosmetics.Wardrobe;
import dev.mikraze.hud.util.Theme;
import java.util.List;
import net.fabricmc.fabric.api.client.keybinding.v1.KeyBindingHelper;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;
import org.lwjgl.glfw.GLFW;

/** Hold the emote key (B), point at an emote, let go. */
public class EmoteWheelScreen extends Screen {
	private final long opened = System.currentTimeMillis();
	private int hovered = -1;
	private final float[] anim = new float[8];

	public EmoteWheelScreen() { super(Component.literal("Emotes")); }

	@Override public boolean isPauseScreen() { return false; }

	@Override public void renderBackground(GuiGraphics g, int mx, int my, float delta) {
		float a = Math.min(1, (System.currentTimeMillis() - opened) / 150f);
		g.fill(0, 0, width, height, Theme.alpha(0x70060306, a));
	}

	@Override public void render(GuiGraphics g, int mx, int my, float delta) {
		super.render(g, mx, my, delta);
		List<String> wheel = Wardrobe.WHEEL;
		int n = Math.max(1, wheel.size());
		float a = Math.min(1, (System.currentTimeMillis() - opened) / 160f);
		float pop = 0.7f + 0.3f * Theme.easeOutBack(a);
		int cx = width / 2, cy = height / 2;
		int r = (int) (Math.min(84, Math.min(width, height) / 3) * pop);
		double dx = mx - cx, dy = my - cy;
		hovered = -1;
		if (dx * dx + dy * dy > 18 * 18) {
			double ang = Math.atan2(dy, dx) + Math.PI / 2; // 0 = up
			ang = (ang + Math.PI * 2 + Math.PI / n) % (Math.PI * 2);
			hovered = (int) (ang / (Math.PI * 2) * n) % n;
		}
		// centre
		Theme.glow(g, cx - 26, cy - 26, 52, 52, Theme.EMBER, 0.5f * a);
		Theme.rect(g, cx - 26, cy - 26, 52, 52, Theme.alpha(Theme.PANEL, a), 26);
		Theme.logo(g, cx - 7, cy - 12, 2, a);
		String mid = hovered >= 0 && hovered < wheel.size() ? Emotes.get(wheel.get(hovered)).name() : "Emotes";
		g.drawCenteredString(font, mid, cx, cy + 6, Theme.alpha(hovered >= 0 ? Theme.GOLD : Theme.MUTED, a));
		for (int i = 0; i < wheel.size(); i++) {
			Emotes.Emote e = Emotes.get(wheel.get(i));
			if (e == null) continue;
			double ang = i / (double) n * Math.PI * 2 - Math.PI / 2;
			int x = cx + (int) (Math.cos(ang) * r), y = cy + (int) (Math.sin(ang) * r);
			anim[i] = Theme.approach(anim[i], i == hovered ? 1 : 0, 0.3f);
			int w = 70 + (int) (anim[i] * 8), h = 22 + (int) (anim[i] * 4);
			if (anim[i] > 0.02f) Theme.glow(g, x - w / 2, y - h / 2, w, h, Theme.EMBER, anim[i] * a);
			Theme.rect(g, x - w / 2, y - h / 2, w, h, Theme.alpha(Theme.lerpColor(0xE0120A0E, 0xF0261318, anim[i]), a), 5);
			if (anim[i] > 0.02f) Theme.fireOutline(g, x - w / 2, y - h / 2, w, h, Theme.time() * 0.2f, anim[i] * a);
			g.drawString(font, String.valueOf(i + 1), x - w / 2 + 5, y - 4, Theme.alpha(Theme.DIM, a), false);
			g.drawCenteredString(font, e.name(), x + 4, y - 4, Theme.alpha(i == hovered ? Theme.TEXT : Theme.MUTED, a));
		}
		String hint = "Let go of " + MikrazeHud.EMOTE_KEY.getTranslatedKeyMessage().getString() + " to play  ·  change these in Cosmetics → Emotes";
		g.drawCenteredString(font, hint, cx, Math.min(height - 14, cy + r + 30), Theme.alpha(Theme.DIM, a));
	}

	private boolean done;

	private void playHovered() {
		if (done) return;
		done = true;
		if (hovered >= 0 && hovered < Wardrobe.WHEEL.size()) Emotes.playSelf(Wardrobe.WHEEL.get(hovered));
		onClose();
	}

	@Override public boolean mouseClicked(MouseButtonEvent e, boolean dbl) {
		if (e.button() == 0) { playHovered(); return true; }
		return super.mouseClicked(e, dbl);
	}

	@Override public boolean keyPressed(KeyEvent e) {
		int k = e.key();
		if (k >= GLFW.GLFW_KEY_1 && k <= GLFW.GLFW_KEY_8) {
			int i = k - GLFW.GLFW_KEY_1;
			if (i < Wardrobe.WHEEL.size()) Emotes.playSelf(Wardrobe.WHEEL.get(i));
			onClose();
			return true;
		}
		return super.keyPressed(e);
	}

	@Override public boolean keyReleased(KeyEvent e) {
		if (MikrazeHud.EMOTE_KEY.matches(e)) { playHovered(); return true; }
		return super.keyReleased(e);
	}

	@Override public void tick() {
		// Released the key while another window had focus: just close.
		InputConstants.Key key = KeyBindingHelper.getBoundKeyOf(MikrazeHud.EMOTE_KEY);
		if (key.getType() == InputConstants.Type.KEYSYM && System.currentTimeMillis() - opened > 300
			&& !InputConstants.isKeyDown(minecraft.getWindow(), key.getValue())) playHovered();
	}
}
