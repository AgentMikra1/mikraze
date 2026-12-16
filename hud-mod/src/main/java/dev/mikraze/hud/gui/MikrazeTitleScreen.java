package dev.mikraze.hud.gui;

import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.platform.cursor.CursorTypes;
import com.mojang.realmsclient.RealmsMainScreen;
import dev.mikraze.hud.MikrazeHud;
import dev.mikraze.hud.TitleGate;
import dev.mikraze.hud.module.Module;
import dev.mikraze.hud.module.Modules;
import dev.mikraze.hud.module.TitleMenu;
import dev.mikraze.hud.util.Config;
import dev.mikraze.hud.util.Recent;
import dev.mikraze.hud.util.Theme;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.LocalTime;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Supplier;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.SharedConstants;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.PlayerFaceRenderer;
import net.minecraft.client.gui.screens.ConnectScreen;
import net.minecraft.client.gui.screens.CreditsAndAttributionScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.multiplayer.JoinMultiplayerScreen;
import net.minecraft.client.gui.screens.multiplayer.SafetyScreen;
import net.minecraft.client.gui.screens.options.AccessibilityOptionsScreen;
import net.minecraft.client.gui.screens.options.LanguageSelectScreen;
import net.minecraft.client.gui.screens.options.OptionsScreen;
import net.minecraft.client.gui.screens.worldselection.SelectWorldScreen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.resolver.ServerAddress;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;
import net.minecraft.util.Util;
import net.minecraft.world.entity.player.PlayerSkin;
import org.lwjgl.glfw.GLFW;

/** The Mikraze home screen: replaces the vanilla title screen (see TitleGate). */
public class MikrazeTitleScreen extends Screen {
	private static final Identifier SKY = id("sky"), FAR = id("far"), MID = id("mid"), NEAR = id("near");
	private static final Identifier CUSTOM = Identifier.fromNamespaceAndPath("mikraze", "title/custom_background");
	private static final Identifier WORLD_ICON = Identifier.fromNamespaceAndPath("mikraze", "title/world_icon");
	/** Shown once per game start: the first home screen fades in slowly. */
	private static boolean firstShown;

	private static Identifier id(String n) { return Identifier.fromNamespaceAndPath("mikraze", "textures/gui/title/title_" + n + ".png"); }

	private record Hit(int x, int y, int w, int h, Runnable action, String tooltip) {
		boolean contains(double mx, double my) { return mx >= x && mx < x + w && my >= y && my < y + h; }
	}

	private final List<Hit> hits = new ArrayList<>();
	private final Map<String, Float> hover = new HashMap<>();
	private final Embers embers = new Embers();
	private final long opened = System.currentTimeMillis();
	private final float fadeMs;
	private float pmx = 0.5f, pmy = 0.5f; // smoothed mouse for parallax
	private Supplier<PlayerSkin> skin;
	private boolean worldIcon;
	private int focus = -1; // keyboard focus in the main buttons
	private final List<Runnable> mainActions = new ArrayList<>();
	private int tip = (int) (Math.random() * 100);
	private long tipSince = System.currentTimeMillis();

	// Custom background image (config/mikraze/background.png), shared between screens.
	private static long customStamp = -1;
	private static int customW, customH;
	private static boolean customOk;

	public MikrazeTitleScreen() {
		super(Component.translatable("narrator.screen.title"));
		fadeMs = firstShown ? 350f : 1100f;
		firstShown = true;
	}

	@Override public boolean isPauseScreen() { return false; }
	@Override public boolean shouldCloseOnEsc() { return false; }

	private static TitleMenu cfg() { return Modules.TITLE_MENU; }

	@Override protected void init() {
		try { skin = minecraft.getSkinManager().createLookup(minecraft.getGameProfile(), false); } catch (Exception e) { skin = null; }
		loadWorldIcon();
		if ("Custom image".equals(cfg().background.get())) loadCustom(minecraft);
	}

	// ---------------------------------------------------------------- background

	@Override public void renderBackground(GuiGraphics g, int mx, int my, float delta) {
		float a = appear(0);
		pmx = Theme.approach(pmx, cfg().parallax.get() ? (float) mx / Math.max(1, width) : 0.5f, 0.06f);
		pmy = Theme.approach(pmy, cfg().parallax.get() ? (float) my / Math.max(1, height) : 0.5f, 0.06f);
		float ox = (pmx - 0.5f) * 2, oy = (pmy - 0.5f) * 2;
		String bg = cfg().background.get();
		if (bg.equals("Panorama")) {
			renderPanorama(g, delta);
			g.fillGradient(0, 0, width, height, 0x40070306, 0x55FF5A1F);
		} else if (bg.equals("Custom image") && customOk) {
			float c = Math.max((width + 24f) / customW, (height + 24f) / customH);
			drawLayer(g, CUSTOM, customW, customH, c, -ox * 10, -oy * 6, 0);
		} else {
			// Pixel-art sunset in four layers that move at different speeds.
			float c = Math.max((width + 40f) / 960f, (height + 24f) / 540f);
			float drift = (float) Math.sin(Theme.time() * 0.05) * 6;
			drawLayer(g, SKY, 960, 540, c, -ox * 3, -oy * 2, 0);
			drawLayer(g, FAR, 600, 270, c * 2, -ox * 7 + drift * 0.3f, -oy * 3, 0);
			drawLayer(g, MID, 600, 270, c * 2, -ox * 12 + drift * 0.6f, -oy * 5, 0);
			drawLayer(g, NEAR, 600, 270, c * 2, -ox * 20 + drift, -oy * 8, 0);
		}
		// Darken the left side so the buttons read well, and the bottom for the footer.
		for (int x = 0; x < Math.min(width, 260); x += 2) {
			float k = 1 - x / 260f;
			g.fill(x, 0, x + 2, height, Theme.alpha(0xC0060306, k * k));
		}
		g.fillGradient(0, height - 40, width, height, 0x00000000, 0xB0060306);
		g.fillGradient(0, 0, width, 30, 0x70060306, 0x00000000);
		if (cfg().embers.get()) embers.render(g, width, height, 0.8f);
		// Fade in from black.
		if (a < 1) g.fill(0, 0, width, height, Theme.alpha(0xFF050305, 1 - a));
	}

	/** Draws a texture scaled by s, centred, shifted by (dx, dy). */
	private void drawLayer(GuiGraphics g, Identifier tex, int tw, int th, float s, float dx, float dy, int unused) {
		float w = tw * s, h = th * s;
		g.pose().pushMatrix();
		g.pose().translate((width - w) / 2f + dx, (height - h) / 2f + dy);
		g.pose().scale(s, s);
		g.blit(RenderPipelines.GUI_TEXTURED, tex, 0, 0, 0, 0, tw, th, tw, th, tw, th);
		g.pose().popMatrix();
	}

	// ---------------------------------------------------------------- foreground

	@Override public void render(GuiGraphics g, int mx, int my, float delta) {
		super.render(g, mx, my, delta);
		hits.clear();
		mainActions.clear();
		Font f = font;
		boolean wide = width >= 420;
		int left = Math.max(14, Math.min(34, width / 18));

		// ---- logo
		int logoY = Math.max(14, (int) (height * 0.13f));
		float la = appear(150);
		int lx = left - (int) ((1 - ease(la)) * 20);
		Theme.logo(g, lx, logoY + 1, 3, la);
		g.pose().pushMatrix();
		g.pose().translate(lx + 28, logoY);
		g.pose().scale(2.6f, 2.6f);
		Theme.fireText(g, "MIKRAZE", 0, 0, 0.18f, true, la);
		g.pose().popMatrix();
		g.drawString(f, "C L I E N T", lx + 29, logoY + 25, Theme.alpha(Theme.MUTED, la), false);
		int tipY = logoY + 38;
		if (cfg().tips.get()) drawTip(g, lx, tipY, Math.min(width - left * 2, Math.max(230, width / 2 - left)), la);

		// ---- main buttons
		int bw = Math.min(160, width - left * 2), bh = 22, gap = 5;
		int by = Math.max(tipY + 22, (int) (height * 0.36f));
		List<Object[]> buttons = new ArrayList<>();
		buttons.add(new Object[]{"Singleplayer", "single", (Runnable) () -> minecraft.setScreen(new SelectWorldScreen(this)), null});
		boolean mpOk = minecraft.allowsMultiplayer();
		buttons.add(new Object[]{"Multiplayer", "multi", (Runnable) () -> {
			if (!mpOk) return;
			minecraft.setScreen(minecraft.options.skipMultiplayerWarning ? new JoinMultiplayerScreen(this) : new SafetyScreen(this));
		}, mpOk ? null : "Multiplayer is turned off for this account"});
		if (minecraft.allowsRealms()) buttons.add(new Object[]{"Realms", "realms", (Runnable) () -> minecraft.setScreen(new RealmsMainScreen(this)), null});
		Screen mods = modsScreen(false);
		if (mods != null) buttons.add(new Object[]{"Mods", "mods", (Runnable) () -> minecraft.setScreen(modsScreen(true)), null});
		if (!wide) buttons.add(new Object[]{"Mikraze menu", "mikraze", (Runnable) () -> minecraft.setScreen(new MikrazeScreen()), null});

		int i = 0;
		for (Object[] b : buttons) {
			float ba = appear(250 + i * 70);
			int x = left - (int) ((1 - ease(ba)) * 30);
			boolean disabled = b[3] != null;
			bigButton(g, x, by, bw, bh, (String) b[0], (String) b[1], i, mx, my, ba, disabled, (Runnable) b[2], (String) b[3]);
			by += bh + gap;
			i++;
		}
		// Options + Quit side by side
		float ba = appear(250 + i * 70);
		int x = left - (int) ((1 - ease(ba)) * 30);
		int half = (bw - gap) / 2;
		bigButton(g, x, by, half, bh, "Options", "options", i++, mx, my, ba, false, () -> minecraft.setScreen(new OptionsScreen(this, minecraft.options)), null);
		bigButton(g, x + half + gap, by, bw - half - gap, bh, "Quit", "quit", i, mx, my, ba, false, minecraft::stop, null);

		// ---- right side: the Mikraze panel
		if (wide) drawPanel(g, mx, my);

		// ---- top right icon buttons
		int ix = width - 8 - 18;
		iconButton(g, ix, 8, "lang", mx, my, () -> minecraft.setScreen(new LanguageSelectScreen(this, minecraft.options, minecraft.getLanguageManager())), "Language");
		ix -= 22;
		iconButton(g, ix, 8, "access", mx, my, () -> minecraft.setScreen(new AccessibilityOptionsScreen(this, minecraft.options)), "Accessibility");
		ix -= 22;
		iconButton(g, ix, 8, "image", mx, my, this::cycleBackground, "Background: " + cfg().background.get() + " (click to change)");
		ix -= 22;
		iconButton(g, ix, 8, "classic", mx, my, () -> minecraft.setScreen(TitleGate.vanilla()), "Classic Minecraft menu");

		// ---- footer
		float fa = appear(500);
		String ver = "Minecraft " + SharedConstants.getCurrentVersion().name() + "  ·  Fabric  ·  Mikraze " + modVersion();
		g.drawString(f, ver, left, height - 12, Theme.alpha(Theme.DIM, fa), false);
		String copy = "Copyright Mojang AB. Do not distribute!";
		int cw = f.width(copy), cx = width - cw - 8;
		boolean ch = in(mx, my, cx, height - 13, cw, 10);
		g.drawString(f, copy, cx, height - 12, Theme.alpha(ch ? Theme.TEXT : Theme.DIM, fa), false);
		if (ch) { g.fill(cx, height - 3, cx + cw, height - 2, Theme.alpha(Theme.TEXT, fa)); g.requestCursor(CursorTypes.POINTING_HAND); }
		hits.add(new Hit(cx, height - 13, cw, 10, () -> minecraft.setScreen(new CreditsAndAttributionScreen(this)), null));

		for (Hit h : hits) if (h.tooltip() != null && h.contains(mx, my)) g.setTooltipForNextFrame(Component.literal(h.tooltip()), mx, my);
	}

	private void drawTip(GuiGraphics g, int x, int y, int maxW, float a) {
		List<String> tips = tips();
		long now = System.currentTimeMillis();
		if (now - tipSince > 7000) { tip++; tipSince = now; }
		float t = (now - tipSince) / 7000f;
		float fade = Math.min(1, Math.min(t * 8, (1 - t) * 8));
		String full = tips.get(Math.floorMod(tip, tips.size()));
		String s = font.width(full) <= maxW - 10 ? full : font.plainSubstrByWidth(full, maxW - 16) + "…";
		g.fill(x, y + 1, x + 2, y + 9, Theme.alpha(Theme.GOLD, a * fade));
		g.drawString(font, s, x + 7, y + 1, Theme.alpha(Theme.GOLD, a * fade), true);
	}

	private List<String> tips() {
		String menu = MikrazeHud.MENU_KEY.getTranslatedKeyMessage().getString();
		String zoom = MikrazeHud.ZOOM_KEY.getTranslatedKeyMessage().getString();
		String look = MikrazeHud.FREELOOK_KEY.getTranslatedKeyMessage().getString();
		return List.of(
			"Press " + menu + " in game to open the Mikraze menu",
			"Hold " + zoom + " to zoom, scroll to zoom further",
			"Hold " + look + " to look around without turning",
			"Drag your HUD around with Edit HUD layout",
			"Recordings show up under Replays in the launcher",
			"Crashed? The launcher explains why and how to fix it",
			"Your playtime is counted per profile in the launcher",
			"Change this background with the picture button, top right");
	}

	private void bigButton(GuiGraphics g, int x, int y, int w, int h, String label, String icon, int index, int mx, int my, float a,
			boolean disabled, Runnable action, String tooltip) {
		mainActions.add(action);
		boolean hov = !disabled && (in(mx, my, x, y, w, h) || focus == index);
		float hv = anim(label, hov);
		int slide = (int) (hv * 4);
		if (hv > 0.02f) Theme.glow(g, x + slide, y, w, h, Theme.EMBER, hv * 0.7f * a);
		Theme.rect(g, x + slide, y, w, h, Theme.alpha(Theme.lerpColor(0xB0120A0E, 0xE0261318, hv), a), 4);
		// fire accent bar on the left that grows on hover
		int barH = (int) (h * (0.45f + 0.55f * hv));
		Theme.rect(g, x + slide, y + (h - barH) / 2, 2, barH, Theme.alpha(Theme.flowing(0, 0.3f), a * (disabled ? 0.3f : 1)), 1);
		if (hv > 0.02f) Theme.fireOutline(g, x + slide, y, w, h, Theme.time() * 0.2f, hv * a);
		int col = disabled ? Theme.DIM : Theme.lerpColor(Theme.TEXT, Theme.GOLD, hv * 0.35f);
		Icons.draw(g, icon, x + slide + 9, y + (h - 8) / 2, Theme.alpha(disabled ? Theme.DIM : hov ? Theme.GOLD : Theme.MUTED, a));
		g.drawString(font, label, x + slide + 23, y + (h - 8) / 2, Theme.alpha(col, a), true);
		if (hov) {
			g.drawString(font, "›", x + slide + w - 12, y + (h - 8) / 2, Theme.alpha(Theme.GOLD, a * hv), false);
			g.requestCursor(CursorTypes.POINTING_HAND);
		}
		hits.add(new Hit(x, y, w, h, disabled ? () -> {} : action, tooltip));
	}

	private void iconButton(GuiGraphics g, int x, int y, String icon, int mx, int my, Runnable action, String tooltip) {
		float a = appear(400);
		boolean hov = in(mx, my, x, y, 18, 18);
		float hv = anim("icon:" + icon, hov);
		Theme.rect(g, x, y, 18, 18, Theme.alpha(Theme.lerpColor(0x90120A0E, 0xE0261318, hv), a), 4);
		if (hv > 0.02f) Theme.fireOutline(g, x, y, 18, 18, Theme.time() * 0.2f, hv * a);
		Icons.draw(g, icon, x + 5, y + 5, Theme.alpha(hov ? Theme.GOLD : Theme.MUTED, a));
		if (hov) g.requestCursor(CursorTypes.POINTING_HAND);
		hits.add(new Hit(x, y, 18, 18, action, tooltip));
	}

	// ---------------------------------------------------------------- right panel

	private void drawPanel(GuiGraphics g, int mx, int my) {
		Font f = font;
		float a = appear(350);
		int pw = Math.min(176, width / 3);
		int px = width - pw - Math.max(12, Math.min(28, width / 20)) + (int) ((1 - ease(a)) * 30);
		int y = Math.max(34, (int) (height * 0.13f));

		// Profile card
		int ph = 36;
		Theme.rect(g, px, y, pw, ph, Theme.alpha(0xC0120A0E, a), 5);
		Theme.fireOutline(g, px, y, pw, ph, Theme.time() * 0.1f, 0.35f * a);
		if (skin != null) {
			try { PlayerFaceRenderer.draw(g, skin.get(), px + 7, y + 7, 22, Theme.alpha(0xFFFFFFFF, a)); } catch (Exception ignored) {}
		}
		String name = minecraft.getUser().getName();
		g.drawString(f, greeting(), px + 36, y + 8, Theme.alpha(Theme.MUTED, a), false);
		g.drawString(f, f.plainSubstrByWidth(name, pw - 44), px + 36, y + 20, Theme.alpha(Theme.TEXT, a), true);
		boolean online = isOnline();
		String chip = online ? "ONLINE" : "OFFLINE";
		int chw = f.width(chip) / 2 + 8;
		int chx = px + pw - chw - 6;
		g.pose().pushMatrix();
		g.pose().translate(chx, y + 6);
		Theme.rect(g, 0, 0, chw, 9, Theme.alpha(online ? 0x5034C759 : 0x50FFFFFF, a), 3);
		g.pose().scale(0.5f, 0.5f);
		g.drawString(f, chip, 8, 5, Theme.alpha(online ? 0xFF7CF0A0 : Theme.MUTED, a), false);
		g.pose().popMatrix();
		y += ph + 10;

		// Jump back in
		if (cfg().recent.get()) {
			List<Object[]> recent = new ArrayList<>();
			Recent.World w = Recent.world;
			Recent.Server s = Recent.server;
			boolean worldOk = w != null && minecraft.getLevelSource().levelExists(w.id());
			if (worldOk) recent.add(new Object[]{w.time(), "world", w.name(), "Singleplayer · " + Recent.ago(w.time()), (Runnable) () -> openWorld(w.id())});
			if (s != null) recent.add(new Object[]{s.time(), "server", s.name(), s.ip() + " · " + Recent.ago(s.time()), (Runnable) () -> joinServer(s)});
			recent.sort((p, q) -> Long.compare((long) q[0], (long) p[0]));
			if (!recent.isEmpty()) {
				header(g, "JUMP BACK IN", px, y, a);
				y += 12;
				for (Object[] r : recent) {
					card(g, px, y, pw, 30, (String) r[1], (String) r[2], (String) r[3], mx, my, a, (Runnable) r[4]);
					y += 34;
				}
				y += 6;
			}
		}

		// Quick toggles
		if (cfg().quick.get() && y + 70 < height - 50) {
			header(g, "QUICK TOGGLES", px, y, a);
			y += 12;
			Module[] q = {Modules.FPS, Modules.KEYSTROKES, Modules.FULLBRIGHT, Modules.TOGGLE_SPRINT, Modules.LOW_FIRE, Modules.CPS};
			int cw = (pw - 4) / 2;
			for (int k = 0; k < q.length; k++) {
				int cx = px + (k % 2) * (cw + 4), cy = y + (k / 2) * 18;
				if (cy + 16 > height - 46) break;
				toggleChip(g, q[k], cx, cy, cw, 15, mx, my, a);
			}
			y += ((q.length + 1) / 2) * 18 + 6;
		}

		// Open the full Mikraze menu / the wardrobe
		int bh = 20, gap = 4;
		int byy = Math.min(y, height - 44);
		int third = (pw - gap * 2) / 3;
		fireButton(g, px, byy, third, bh, "Menu", "panel:menu", mx, my, a, () -> minecraft.setScreen(new MikrazeScreen()),
			"All " + Modules.ALL.size() + " modules. In game: " + MikrazeHud.MENU_KEY.getTranslatedKeyMessage().getString());
		fireButton(g, px + third + gap, byy, third, bh, "Cosmetics", "panel:cos", mx, my, a, () -> minecraft.setScreen(new WardrobeScreen(this)),
			"Capes, hats, wings, pets and emotes only Mikraze players see");
		int n = dev.mikraze.hud.social.Social.unreadTotal();
		fireButton(g, px + (third + gap) * 2, byy, pw - (third + gap) * 2, bh, n > 0 ? "Friends " + (n > 99 ? "99+" : n) : "Friends", "panel:friends", mx, my, a,
			() -> minecraft.setScreen(new FriendsScreen(this)), "Chat with friends and join their servers. In game: "
				+ MikrazeHud.FRIENDS_KEY.getTranslatedKeyMessage().getString());
	}

	private void fireButton(GuiGraphics g, int x, int y, int w, int h, String lbl, String key, int mx, int my, float a, Runnable action, String tip) {
		boolean hov = in(mx, my, x, y, w, h);
		float hv = anim(key, hov);
		if (hv > 0.02f) Theme.glow(g, x, y, w, h, Theme.EMBER, hv * a);
		for (int k = 0; k < w; k++)
			g.fill(x + k, y + (k == 0 || k == w - 1 ? 1 : 0), x + k + 1, y + h - (k == 0 || k == w - 1 ? 1 : 0),
				Theme.alpha(Theme.flowing(k / (float) w * 0.5f, 0.25f), a * (0.85f + 0.15f * hv)));
		g.drawString(font, lbl, x + (w - font.width(lbl)) / 2, y + 6, Theme.alpha(0xFF1A0606, a), false);
		if (hov) g.requestCursor(CursorTypes.POINTING_HAND);
		hits.add(new Hit(x, y, w, h, action, tip));
	}

	private void header(GuiGraphics g, String s, int x, int y, float a) {
		g.pose().pushMatrix();
		g.pose().translate(x + 1, y);
		g.pose().scale(0.75f, 0.75f);
		g.drawString(font, s, 0, 0, Theme.alpha(Theme.DIM, a), false);
		g.pose().popMatrix();
		int tw = (int) (font.width(s) * 0.75f) + 6;
		Theme.fireBar(g, x + tw, y + 3, Math.max(0, 60 - tw), 1, Theme.time() * 0.1f, 0.3f * a);
	}

	private void card(GuiGraphics g, int x, int y, int w, int h, String kind, String title, String sub, int mx, int my, float a, Runnable action) {
		boolean hov = in(mx, my, x, y, w, h);
		float hv = anim("card:" + kind, hov);
		if (hv > 0.02f) Theme.glow(g, x, y, w, h, Theme.EMBER, hv * 0.6f * a);
		Theme.rect(g, x, y, w, h, Theme.alpha(Theme.lerpColor(0xB0120A0E, 0xE0261318, hv), a), 5);
		if (hv > 0.02f) Theme.fireOutline(g, x, y, w, h, Theme.time() * 0.2f, hv * a);
		int ix = x + 5, iy = y + 5;
		if (kind.equals("world") && worldIcon) {
			g.blit(RenderPipelines.GUI_TEXTURED, WORLD_ICON, ix, iy, 0, 0, 20, 20, 64, 64, 64, 64, Theme.alpha(0xFFFFFFFF, a));
		} else {
			Theme.rect(g, ix, iy, 20, 20, Theme.alpha(0x60000000, a), 3);
			Icons.draw(g, kind.equals("world") ? "single" : "multi", ix + 6, iy + 6, Theme.alpha(Theme.GOLD, a));
		}
		g.drawString(font, fit(title, w - 48), x + 31, y + 6, Theme.alpha(Theme.TEXT, a), true);
		g.drawString(font, fit(sub, w - 48), x + 31, y + 17, Theme.alpha(Theme.MUTED, a), false);
		// play triangle
		int tx = x + w - 13, ty = y + h / 2 - 4;
		int pc = Theme.alpha(hov ? Theme.GOLD : Theme.DIM, a);
		for (int k = 0; k < 4; k++) g.fill(tx + k, ty + k, tx + k + 1, ty + 8 - k, pc);
		if (hov) g.requestCursor(CursorTypes.POINTING_HAND);
		hits.add(new Hit(x, y, w, h, action, null));
	}

	private void toggleChip(GuiGraphics g, Module m, int x, int y, int w, int h, int mx, int my, float a) {
		boolean hov = in(mx, my, x, y, w, h);
		m.anim = Theme.approach(m.anim, m.enabled ? 1 : 0, 0.22f);
		Theme.rect(g, x, y, w, h, Theme.alpha(hov ? 0xE0261318 : 0xB0120A0E, a), 4);
		if (m.anim > 0.02f) Theme.fireOutline(g, x, y, w, h, Theme.time() * 0.15f, m.anim * 0.8f * a);
		// mini switch
		int sx = x + w - 17, sy = y + 4;
		Theme.rect(g, sx, sy, 13, 7, Theme.alpha(Theme.lerpColor(0x60FFFFFF, Theme.EMBER, m.anim), a), 3);
		int kx = sx + 1 + (int) (m.anim * 6);
		Theme.rect(g, kx, sy + 1, 5, 5, Theme.alpha(0xFFFFF4EE, a), 2);
		String label = m == Modules.TOGGLE_SPRINT ? "Sprint" : m.name;
		g.drawString(font, font.plainSubstrByWidth(label, w - 24), x + 5, y + 4, Theme.alpha(m.enabled ? Theme.TEXT : Theme.MUTED, a), false);
		if (hov) g.requestCursor(CursorTypes.POINTING_HAND);
		hits.add(new Hit(x, y, w, h, () -> { m.toggle(); Config.save(); }, m.description));
	}

	// ---------------------------------------------------------------- actions

	private void openWorld(String id) {
		minecraft.createWorldOpenFlows().openWorld(id, () -> minecraft.setScreen(this));
	}

	private void joinServer(Recent.Server s) {
		if (!minecraft.allowsMultiplayer()) return;
		ServerData data = new ServerData(s.name(), s.ip(), ServerData.Type.OTHER);
		// Use the saved entry when there is one, so its resource pack choice is kept.
		try {
			var list = new net.minecraft.client.multiplayer.ServerList(minecraft);
			list.load();
			for (int k = 0; k < list.size(); k++) if (list.get(k).ip.equalsIgnoreCase(s.ip())) { data = list.get(k); break; }
		} catch (Exception ignored) {}
		ConnectScreen.startConnecting(this, minecraft, ServerAddress.parseString(s.ip()), data, false, null);
	}

	private void cycleBackground() {
		var bg = cfg().background;
		bg.cycle(1);
		if (bg.get().equals("Custom image") && !loadCustom(minecraft)) {
			Path dir = customFile().getParent();
			try { Files.createDirectories(dir); } catch (Exception ignored) {}
			Util.getPlatform().openPath(dir);
			minecraft.getToastManager().addToast(new net.minecraft.client.gui.components.toasts.SystemToast(
				net.minecraft.client.gui.components.toasts.SystemToast.SystemToastId.PERIODIC_NOTIFICATION,
				Component.literal("Pick your own background"),
				Component.literal("Put a background.png in the folder that just opened")));
		}
		Config.save();
	}

	private Screen modsScreen(boolean create) {
		if (!FabricLoader.getInstance().isModLoaded("modmenu")) return null;
		if (!create) return this;
		try {
			return (Screen) Class.forName("com.terraformersmc.modmenu.gui.ModsScreen").getConstructor(Screen.class).newInstance(this);
		} catch (Exception e) {
			return null;
		}
	}

	// ---------------------------------------------------------------- textures

	private static Path customFile() { return FabricLoader.getInstance().getConfigDir().resolve("mikraze").resolve("background.png"); }

	/** Loads config/mikraze/background.png when it changed. Returns whether a custom image is ready. */
	private static boolean loadCustom(net.minecraft.client.Minecraft mc) {
		Path p = customFile();
		try {
			if (!Files.exists(p)) { customOk = false; return false; }
			long stamp = Files.getLastModifiedTime(p).toMillis() ^ Files.size(p);
			if (stamp == customStamp && customOk) return true;
			try (InputStream in = Files.newInputStream(p)) {
				NativeImage img = NativeImage.read(in);
				customW = img.getWidth();
				customH = img.getHeight();
				mc.getTextureManager().register(CUSTOM, new DynamicTexture(() -> "mikraze background", img));
			}
			customStamp = stamp;
			customOk = true;
		} catch (Exception e) {
			System.err.println("[Mikraze] Couldn't load " + p + " (it has to be a PNG): " + e);
			customOk = false;
		}
		return customOk;
	}

	private void loadWorldIcon() {
		worldIcon = false;
		Recent.World w = Recent.world;
		if (w == null) return;
		try {
			Path icon = minecraft.getLevelSource().getLevelPath(w.id()).resolve("icon.png");
			if (!Files.exists(icon)) return;
			try (InputStream in = Files.newInputStream(icon)) {
				NativeImage img = NativeImage.read(in);
				if (img.getWidth() != 64 || img.getHeight() != 64) { img.close(); return; }
				minecraft.getTextureManager().register(WORLD_ICON, new DynamicTexture(() -> "mikraze world icon", img));
				worldIcon = true;
			}
		} catch (Exception ignored) {}
	}

	// ---------------------------------------------------------------- helpers

	private String greeting() {
		int h = LocalTime.now().getHour();
		return h < 5 ? "Up late," : h < 12 ? "Good morning," : h < 18 ? "Good afternoon," : "Good evening,";
	}

	private boolean isOnline() {
		String t = minecraft.getUser().getAccessToken();
		return t != null && t.length() > 20;
	}

	private static String modVersion() {
		return FabricLoader.getInstance().getModContainer("mikraze")
			.map(c -> c.getMetadata().getVersion().getFriendlyString().replaceAll("\\+.*", "")).orElse("");
	}

	private String fit(String s, int w) {
		return font.width(s) <= w ? s : font.plainSubstrByWidth(s, w - font.width("…")) + "…";
	}

	private float anim(String key, boolean on) {
		float v = Theme.approach(hover.getOrDefault(key, 0f), on ? 1 : 0, 0.25f);
		hover.put(key, v);
		return v;
	}

	/** 0..1 appear progress for something that starts after `delay` ms. */
	private float appear(int delay) {
		float scale = fadeMs / 1100f;
		return Math.max(0, Math.min(1, (System.currentTimeMillis() - opened - delay * scale) / (fadeMs * 0.6f)));
	}

	private static float ease(float t) { return 1 - (float) Math.pow(1 - t, 3); }

	private static boolean in(double mx, double my, int x, int y, int w, int h) { return mx >= x && mx < x + w && my >= y && my < y + h; }

	@Override public boolean mouseClicked(MouseButtonEvent e, boolean doubleClick) {
		if (e.button() == 0) {
			for (Hit h : List.copyOf(hits)) {
				if (h.contains(e.x(), e.y())) {
					playClick();
					h.action().run();
					return true;
				}
			}
		}
		return super.mouseClicked(e, doubleClick);
	}

	@Override public boolean keyPressed(KeyEvent e) {
		int k = e.key();
		int n = mainActions.size();
		if (n > 0 && (k == GLFW.GLFW_KEY_DOWN || k == GLFW.GLFW_KEY_TAB && (e.modifiers() & GLFW.GLFW_MOD_SHIFT) == 0)) { focus = (focus + 1) % n; return true; }
		if (n > 0 && (k == GLFW.GLFW_KEY_UP || k == GLFW.GLFW_KEY_TAB)) { focus = focus <= 0 ? n - 1 : focus - 1; return true; }
		if (focus >= 0 && focus < n && (k == GLFW.GLFW_KEY_ENTER || k == GLFW.GLFW_KEY_KP_ENTER || k == GLFW.GLFW_KEY_SPACE)) {
			playClick();
			mainActions.get(focus).run();
			return true;
		}
		if (MikrazeHud.MENU_KEY.matches(e)) { minecraft.setScreen(new MikrazeScreen()); return true; }
		return super.keyPressed(e);
	}

	@Override public void mouseMoved(double mx, double my) { focus = -1; }

	private void playClick() {
		minecraft.getSoundManager().play(net.minecraft.client.resources.sounds.SimpleSoundInstance.forUI(
			net.minecraft.sounds.SoundEvents.UI_BUTTON_CLICK, 1.0f));
	}
}
