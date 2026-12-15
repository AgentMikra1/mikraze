package dev.mikraze.hud.gui;

import com.mojang.blaze3d.platform.cursor.CursorTypes;
import dev.mikraze.hud.MikrazeHud;
import dev.mikraze.hud.cosmetics.Capes;
import dev.mikraze.hud.cosmetics.Catalog;
import dev.mikraze.hud.cosmetics.CosmeticsNet;
import dev.mikraze.hud.cosmetics.Emotes;
import dev.mikraze.hud.cosmetics.Slot;
import dev.mikraze.hud.cosmetics.Wardrobe;
import dev.mikraze.hud.util.Theme;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.client.renderer.entity.state.LivingEntityRenderState;
import net.minecraft.network.chat.Component;
import org.joml.Quaternionf;
import org.joml.Vector3f;

/** Pick your cape, hat, wings, pet, aura, trail, badge and emote wheel. */
public class WardrobeScreen extends Screen {
	private enum Tab { CAPE, HAT, WINGS, PET, AURA, TRAIL, BADGE, EMOTES }
	private static Tab lastTab = Tab.CAPE;

	private final Screen parent;
	private Tab tab = lastTab;
	private final long opened = System.currentTimeMillis();
	private final Embers embers = new Embers();
	private float spin = 200, spinTarget = 200, scroll, scrollTarget, tabX = -1, tabW;
	private boolean dragging, changed;
	private double dragLast;

	/** A clickable area; clipY/clipH limit it to the scrolling grid (clipH 0 = no limit). */
	private record Hit(int x, int y, int w, int h, int button, Runnable action, int clipY, int clipH) {
		Hit(int x, int y, int w, int h, int button, Runnable action) { this(x, y, w, h, button, action, 0, 0); }
		boolean contains(double mx, double my) {
			if (clipH > 0 && (my < clipY || my >= clipY + clipH)) return false;
			return mx >= x && mx < x + w && my >= y && my < y + h;
		}
	}
	private int clipY, clipH;
	private final List<Hit> hits = new ArrayList<>();

	public WardrobeScreen(Screen parent) {
		super(Component.literal("Mikraze cosmetics"));
		this.parent = parent;
	}

	@Override public boolean isPauseScreen() { return false; }

	@Override public void renderBackground(GuiGraphics g, int mx, int my, float delta) {
		float a = Math.min(1f, (System.currentTimeMillis() - opened) / 220f);
		if (minecraft.level != null) renderBlurredBackground(g);
		else if (parent != null) parent.renderBackground(g, -1, -1, delta);
		g.fill(0, 0, width, height, Theme.alpha(0xC0060306, a));
		g.fillGradient(0, height / 2, width, height, 0x00000000, Theme.alpha(0x55FF3A1F, a));
		embers.render(g, width, height, a);
	}

	@Override public void render(GuiGraphics g, int mx, int my, float delta) {
		super.render(g, mx, my, delta);
		hits.clear();
		Font f = font;
		int pw = Math.min(540, width - 20), ph = Math.min(320, height - 20);
		int px = (width - pw) / 2, py = (height - ph) / 2;
		Theme.glow(g, px, py, pw, ph, Theme.EMBER, 1f);
		Theme.rect(g, px, py, pw, ph, Theme.PANEL, 6);
		Theme.fireOutline(g, px, py, pw, ph, Theme.time() * 0.15f, 0.9f);

		// Header
		Theme.logo(g, px + 12, py + 11, 2, 1f);
		g.pose().pushMatrix();
		g.pose().translate(px + 34, py + 10);
		g.pose().scale(1.6f, 1.6f);
		Theme.fireText(g, "COSMETICS", 0, 0, 0.3f, true, 1f);
		g.pose().popMatrix();
		g.drawString(f, Catalog.count() + " items  ·  " + Emotes.ALL.size() + " emotes", px + 34, py + 26, Theme.DIM, false);

		// Preview
		int prevW = Math.min(140, pw / 3), prevX = px + 10, prevY = py + 42, prevH = ph - 42 - 34;
		Theme.rect(g, prevX, prevY, prevW, prevH, 0x60000000, 5);
		drawPreview(g, prevX, prevY, prevW, prevH, mx, my);

		// Tabs
		int bodyX = prevX + prevW + 10, bodyW = px + pw - 10 - bodyX;
		Tab[] tabs = Tab.values();
		int tx = bodyX, ty = py + 42;
		int[] xs = new int[tabs.length], ws = new int[tabs.length];
		int rowW = 0;
		for (int i = 0; i < tabs.length; i++) { ws[i] = f.width(label(tabs[i])) + 10; rowW += ws[i] + 2; }
		boolean small = rowW > bodyW;
		for (int i = 0; i < tabs.length; i++) {
			if (small) ws[i] = Math.max(16, (bodyW - 2 * tabs.length) / tabs.length);
			xs[i] = tx;
			tx += ws[i] + 2;
		}
		int sel = tab.ordinal();
		if (tabX < 0) { tabX = xs[sel]; tabW = ws[sel]; }
		tabX = Theme.approach(tabX, xs[sel], 0.25f);
		tabW = Theme.approach(tabW, ws[sel], 0.25f);
		Theme.rect(g, bodyX - 2, ty - 2, Math.min(bodyW + 4, tx - bodyX + 2), 18, 0x80000000, 5);
		for (int i = 0; i < (int) tabW; i++)
			g.fill((int) tabX + i, ty + 1, (int) tabX + i + 1, ty + 13, Theme.flowing(i / tabW * 0.5f, 0.2f));
		for (int i = 0; i < tabs.length; i++) {
			Tab t = tabs[i];
			String l = label(t);
			if (small) l = f.plainSubstrByWidth(l, ws[i] - 4);
			boolean active = t == tab, hov = !active && in(mx, my, xs[i], ty, ws[i], 14);
			g.drawString(f, l, xs[i] + (ws[i] - f.width(l)) / 2, ty + 3, active ? 0xFF1A0606 : hov ? Theme.TEXT : Theme.MUTED, false);
			hits.add(new Hit(xs[i], ty, ws[i], 14, 0, () -> { tab = t; lastTab = t; scrollTarget = 0; }));
		}

		// Grid
		int gridY = ty + 20, gridH = py + ph - 34 - gridY;
		int cols = Math.max(2, bodyW / 100), gap = 5;
		int cw = (bodyW - gap * (cols - 1)) / cols, ch = 38;
		List<Object> items = new ArrayList<>();
		if (tab == Tab.EMOTES) items.addAll(Emotes.list());
		else { items.add(null); items.addAll(Catalog.in(slot(tab))); }
		int rows = (items.size() + cols - 1) / cols;
		int contentH = rows * (ch + gap) - gap;
		scrollTarget = Math.max(0, Math.min(scrollTarget, Math.max(0, contentH - gridH)));
		scroll = Theme.approach(scroll, scrollTarget, 0.3f);
		clipY = gridY;
		clipH = gridH;
		g.enableScissor(bodyX, gridY, bodyX + bodyW, gridY + gridH);
		for (int i = 0; i < items.size(); i++) {
			int cx = bodyX + (i % cols) * (cw + gap), cy = gridY + (i / cols) * (ch + gap) - (int) scroll;
			if (cy + ch < gridY || cy > gridY + gridH) continue;
			boolean visible = my >= gridY && my < gridY + gridH;
			if (items.get(i) instanceof Emotes.Emote e) emoteCard(g, e, cx, cy, cw, ch, mx, my, visible);
			else itemCard(g, (Catalog.Item) items.get(i), cx, cy, cw, ch, mx, my, visible);
		}
		g.disableScissor();
		if (contentH > gridH) {
			int barH = Math.max(14, gridH * gridH / contentH);
			int barY = gridY + (int) ((gridH - barH) * (scroll / Math.max(1, contentH - gridH)));
			Theme.rect(g, bodyX + bodyW + 3, barY, 2, barH, 0x80FF7A2E, 1);
		}

		// Footer
		int fy = py + ph - 26;
		Theme.fireBar(g, px + 10, fy - 6, pw - 20, 1, Theme.time() * 0.15f + 0.3f, 0.25f);
		String hint = tab == Tab.EMOTES
			? "Click to try it  ·  right-click to put it on your wheel (hold " + MikrazeHud.EMOTE_KEY.getTranslatedKeyMessage().getString() + " in game)"
			: CosmeticsNet.status();
		String shown = f.plainSubstrByWidth(hint, pw - 90);
		if (shown.length() < hint.length()) shown = f.plainSubstrByWidth(hint, pw - 96) + "…";
		g.drawString(f, shown, px + 14, fy + 5, tab == Tab.EMOTES ? Theme.MUTED : CosmeticsNet.canShare() ? Theme.MUTED : Theme.GOLD, false);
		String done = "Done";
		int dw = f.width(done) + 20, dx = px + pw - 12 - dw;
		boolean dh = in(mx, my, dx, fy, dw, 18);
		Theme.rect(g, dx, fy, dw, 18, dh ? 0x40FF5A1F : 0x20FFFFFF, 4);
		g.drawString(f, done, dx + 10, fy + 5, Theme.TEXT, false);
		hits.add(new Hit(dx, fy, dw, 18, 0, this::onClose));
	}

	private static String label(Tab t) { return t == Tab.EMOTES ? "Emotes" : slot(t).label; }
	private static Slot slot(Tab t) { return Slot.valueOf(t.name()); }

	private void itemCard(GuiGraphics g, Catalog.Item item, int x, int y, int w, int h, int mx, int my, boolean visible) {
		Slot s = slot(tab);
		String worn = Wardrobe.MINE.get(s);
		boolean on = item == null ? worn == null : item.id().equals(worn);
		boolean hov = visible && in(mx, my, x, y, w, h);
		if (hov || on) Theme.glow(g, x, y, w, h, Theme.EMBER, on ? 0.8f : 0.4f);
		Theme.rect(g, x, y, w, h, hov ? Theme.CARD_HOVER : Theme.CARD, 5);
		if (on) Theme.fireOutline(g, x, y, w, h, Theme.time() * 0.2f, 1f);
		// icon
		int ix = x + 6, iy = y + 5;
		if (item == null) {
			Theme.rect(g, ix, iy, 18, 28, 0x40FFFFFF, 3);
			g.drawCenteredString(font, "×", ix + 9, iy + 10, Theme.DIM);
		} else if (s == Slot.CAPE) {
			g.blit(RenderPipelines.GUI_TEXTURED, Capes.file(item), ix + 2, iy, 1, 1, 14, 28, 10, 16, 64, 32);
		} else if (s == Slot.BADGE) {
			Theme.rect(g, ix, iy + 4, 18, 18, 0x50000000, 4);
			g.pose().pushMatrix();
			g.pose().translate(ix + 9, iy + 9);
			g.pose().scale(1.6f, 1.6f);
			g.drawCenteredString(font, item.symbol(), 0, -3, item.color());
			g.pose().popMatrix();
		} else {
			Theme.rect(g, ix, iy + 4, 18, 18, item.color(), 4);
			Theme.rect(g, ix + 3, iy + 7, 6, 4, 0x50FFFFFF, 2);
		}
		String name = item == null ? "None" : item.name();
		g.drawString(font, fit(name, w - 34), x + 30, y + 9, on ? Theme.TEXT : Theme.lerpColor(Theme.MUTED, Theme.TEXT, hov ? 1 : 0.5f), true);
		String sub = on ? "Wearing" : item == null ? "Take it off" : item.frames() > 1 ? "Animated" : s.label.substring(0, s.label.length() - 1);
		g.drawString(font, fit(sub, w - 34), x + 30, y + 21, on ? Theme.GOLD : Theme.DIM, false);
		if (hov) g.requestCursor(CursorTypes.POINTING_HAND);
		hits.add(new Hit(x, y, w, h, 0, () -> {
			if (item == null || on) Wardrobe.MINE.remove(s);
			else Wardrobe.MINE.put(s, item.id());
			changed = true;
			if (s == Slot.CAPE || s == Slot.WINGS) spinTarget = 20; // show the back
			else if (s == Slot.HAT || s == Slot.BADGE) spinTarget = 200;
		}, clipY, clipH));
	}

	private void emoteCard(GuiGraphics g, Emotes.Emote e, int x, int y, int w, int h, int mx, int my, boolean visible) {
		boolean hov = visible && in(mx, my, x, y, w, h);
		boolean playing = e.id().equals(Emotes.playing(Wardrobe.self()));
		int slotIdx = Wardrobe.WHEEL.indexOf(e.id());
		if (hov || playing) Theme.glow(g, x, y, w, h, Theme.EMBER, 0.5f);
		Theme.rect(g, x, y, w, h, hov ? Theme.CARD_HOVER : Theme.CARD, 5);
		if (playing) Theme.fireOutline(g, x, y, w, h, Theme.time() * 0.2f, 1f);
		g.drawString(font, fit(e.name(), w - 30), x + 8, y + 9, Theme.TEXT, true);
		g.drawString(font, e.seconds() > 0 ? String.format("%.1fs", e.seconds()) : "Loops until you move", x + 8, y + 21, Theme.DIM, false);
		if (slotIdx >= 0) {
			String star = "★" + (slotIdx + 1);
			g.drawString(font, star, x + w - font.width(star) - 6, y + 9, Theme.GOLD, false);
		}
		if (hov) g.requestCursor(CursorTypes.POINTING_HAND);
		hits.add(new Hit(x, y, w, h, 0, () -> {
			if (minecraft.player != null) Emotes.play(Wardrobe.self(), e.id());
			spinTarget = 200;
		}, clipY, clipH));
		hits.add(new Hit(x, y, w, h, 1, () -> {
			if (slotIdx >= 0) Wardrobe.WHEEL.remove(e.id());
			else if (Wardrobe.WHEEL.size() < 8) Wardrobe.WHEEL.add(e.id());
			changed = true;
		}, clipY, clipH));
	}

	private void drawPreview(GuiGraphics g, int x, int y, int w, int h, int mx, int my) {
		var player = minecraft.player;
		if (player == null) {
			Catalog.Item cape = Catalog.get(Slot.CAPE, Wardrobe.MINE.get(Slot.CAPE));
			if (cape != null) {
				int cw = Math.min(w - 40, 60), chh = cw * 16 / 10;
				g.blit(RenderPipelines.GUI_TEXTURED, Capes.file(cape), x + (w - cw) / 2, y + 20, 1, 1, cw, chh, 10, 16, 64, 32);
			}
			String[] lines = {"Join a world to see", "yourself in 3D here"};
			for (int i = 0; i < lines.length; i++) g.drawCenteredString(font, lines[i], x + w / 2, y + h - 30 + i * 11, Theme.DIM);
			return;
		}
		spin = Theme.approach(spin, spinTarget, dragging ? 1 : 0.12f);
		if (!dragging && Math.abs(spin - spinTarget) < 0.5f) { spinTarget += 0.15f; }
		EntityRenderState st = minecraft.getEntityRenderDispatcher().getRenderer(player).createRenderState(player, 1.0f);
		st.lightCoords = 15728880;
		st.shadowPieces.clear();
		st.outlineColor = 0;
		if (st instanceof LivingEntityRenderState l) {
			l.bodyRot = spin;
			l.yRot = 0;
			l.xRot = 0;
			l.boundingBoxWidth /= l.scale;
			l.boundingBoxHeight /= l.scale;
			l.scale = 1;
		}
		Quaternionf pose = new Quaternionf().rotateZ((float) Math.PI);
		Quaternionf cam = new Quaternionf().rotateX(-0.12f);
		pose.mul(cam);
		int scale = (int) Math.min(w * 0.45f, h * 0.34f);
		g.submitEntityRenderState(st, scale, new Vector3f(0, st.boundingBoxHeight / 2 + 0.0625f, 0), pose, cam, x, y, x + w, y + h);
		g.drawCenteredString(font, "Drag to turn", x + w / 2, y + h - 12, Theme.DIM);
		if (in(mx, my, x, y, w, h)) g.requestCursor(dragging ? CursorTypes.RESIZE_EW : CursorTypes.POINTING_HAND);
		hits.add(new Hit(x, y, w, h, 0, () -> {}));
	}

	private String fit(String s, int w) {
		return font.width(s) <= w ? s : font.plainSubstrByWidth(s, w - font.width("…")) + "…";
	}

	private static boolean in(double mx, double my, int x, int y, int w, int h) { return mx >= x && mx < x + w && my >= y && my < y + h; }

	@Override public boolean mouseClicked(MouseButtonEvent e, boolean dbl) {
		int pw = Math.min(540, width - 20), ph = Math.min(320, height - 20);
		int px = (width - pw) / 2, py = (height - ph) / 2;
		int prevW = Math.min(140, pw / 3);
		if (minecraft.player != null && e.button() == 0 && in(e.x(), e.y(), px + 10, py + 42, prevW, ph - 76)) {
			dragging = true;
			dragLast = e.x();
			return true;
		}
		for (Hit h : List.copyOf(hits)) {
			if (h.button() == e.button() && h.contains(e.x(), e.y())) {
				h.action().run();
				return true;
			}
		}
		// Click outside the panel closes it, like the launcher.
		if (!in(e.x(), e.y(), px, py, pw, ph)) { onClose(); return true; }
		return super.mouseClicked(e, dbl);
	}

	@Override public boolean mouseDragged(MouseButtonEvent e, double dx, double dy) {
		if (dragging) {
			spinTarget += (float) (e.x() - dragLast) * 2.2f;
			spin = spinTarget;
			dragLast = e.x();
			return true;
		}
		return super.mouseDragged(e, dx, dy);
	}

	@Override public boolean mouseReleased(MouseButtonEvent e) {
		dragging = false;
		return super.mouseReleased(e);
	}

	@Override public boolean mouseScrolled(double mx, double my, double dx, double dy) {
		scrollTarget -= (float) dy * 24;
		return true;
	}

	@Override public void onClose() {
		if (changed) CosmeticsNet.save();
		minecraft.setScreen(parent);
	}
}
