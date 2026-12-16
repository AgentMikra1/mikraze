package dev.mikraze.hud.gui;

import dev.mikraze.hud.MikrazeHud;
import dev.mikraze.hud.module.Category;
import dev.mikraze.hud.module.HudModule;
import dev.mikraze.hud.module.Module;
import dev.mikraze.hud.module.Modules;
import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.setting.ChoiceSetting;
import dev.mikraze.hud.setting.Setting;
import dev.mikraze.hud.setting.SliderSetting;
import dev.mikraze.hud.util.Config;
import dev.mikraze.hud.util.Theme;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

/** The Right Shift menu. */
public class MikrazeScreen extends Screen {
	private static Category lastTab = Category.HUD;

	private Category tab = lastTab;
	private Module selected;
	private final long opened = System.currentTimeMillis();
	private final Embers embers = new Embers();
	private float tabX = -1, tabW, settingsAnim, scroll, scrollTarget;
	private SliderSetting dragging;
	/** Typing anywhere searches every module. */
	private static String query = "";
	private int dragX, dragW;

	/** A clickable area. clipY/clipH limit it to the scrolling card area (-1 = no limit). */
	private record Hit(int x, int y, int w, int h, int button, Runnable action, int clipY, int clipH) {
		Hit(int x, int y, int w, int h, int button, Runnable action) { this(x, y, w, h, button, action, -1, 0); }
		boolean contains(double mx, double my) {
			if (clipY >= 0 && (my < clipY || my >= clipY + clipH)) return false;
			return mx >= x && mx < x + w && my >= y && my < y + h;
		}
	}
	private final List<Hit> hits = new ArrayList<>();

	public MikrazeScreen() { super(Component.literal("Mikraze")); }

	@Override public boolean isPauseScreen() { return false; }

	@Override public void renderBackground(GuiGraphics g, int mx, int my, float delta) {
		float a = Math.min(1f, (System.currentTimeMillis() - opened) / 220f);
		renderBlurredBackground(g);
		g.fill(0, 0, width, height, Theme.alpha(0xD0060306, a));
		g.fillGradient(0, height / 2, width, height, 0x00000000, Theme.alpha(0x55FF3A1F, a));
		embers.render(g, width, height, a);
	}

	@Override public void render(GuiGraphics g, int mx, int my, float delta) {
		super.render(g, mx, my, delta);
		hits.clear();
		Font f = font;
		float t = Math.min(1f, (System.currentTimeMillis() - opened) / 260f);
		float pop = 0.88f + 0.12f * Theme.easeOutBack(t);

		int pw = Math.min(470, width - 30), ph = Math.min(300, height - 30);
		int px = (width - pw) / 2, py = (height - ph) / 2;

		g.pose().pushMatrix();
		g.pose().translate(width / 2f, height / 2f);
		g.pose().scale(pop, pop);
		g.pose().translate(-width / 2f, -height / 2f);
		// Mouse coordinates in panel space (undo the pop scale).
		double lmx = (mx - width / 2.0) / pop + width / 2.0, lmy = (my - height / 2.0) / pop + height / 2.0;

		float shift = Theme.time() * 0.15f;
		Theme.glow(g, px, py, pw, ph, Theme.EMBER, 1f);
		Theme.rect(g, px, py, pw, ph, Theme.PANEL, 6);
		Theme.fireOutline(g, px, py, pw, ph, shift, 0.9f);

		// Header
		Theme.logo(g, px + 12, py + 11, 2, 1f);
		g.pose().pushMatrix();
		g.pose().translate(px + 34, py + 10);
		g.pose().scale(1.6f, 1.6f);
		Theme.fireText(g, "MIKRAZE", 0, 0, 0.3f, true, 1f);
		g.pose().popMatrix();
		g.drawString(f, Modules.ALL.size() + " modules", px + 34, py + 26, Theme.DIM, false);

		// Tabs with a sliding fire pill
		int tx = px + pw - 12;
		Category[] cats = Category.values();
		int[] xs = new int[cats.length], ws = new int[cats.length];
		for (int i = cats.length - 1; i >= 0; i--) {
			ws[i] = f.width(cats[i].label) + 16;
			tx -= ws[i];
			xs[i] = tx;
			tx -= 4;
		}
		int sel = tab.ordinal();
		if (tabX < 0) { tabX = xs[sel]; tabW = ws[sel]; }
		float pillAlpha = query.isEmpty() ? 1f : 0.25f;
		tabX = Theme.approach(tabX, xs[sel], 0.25f);
		tabW = Theme.approach(tabW, ws[sel], 0.25f);
		Theme.rect(g, xs[0] - 3, py + 11, xs[cats.length - 1] + ws[cats.length - 1] - xs[0] + 6, 20, 0x80000000, 5);
		Theme.glow(g, (int) tabX, py + 14, (int) tabW, 14, Theme.EMBER, 0.6f);
		for (int i = 0; i < (int) tabW; i++)
			g.fill((int) tabX + i, py + 14 + (i == 0 || i == (int) tabW - 1 ? 1 : 0), (int) tabX + i + 1, py + 28 - (i == 0 || i == (int) tabW - 1 ? 1 : 0), Theme.alpha(Theme.flowing(i / tabW * 0.5f, 0.2f), pillAlpha));
		for (int i = 0; i < cats.length; i++) {
			Category c = cats[i];
			boolean active = c == tab && query.isEmpty();
			boolean hov = !active && in(lmx, lmy, xs[i], py + 14, ws[i], 14);
			g.drawString(f, c.label, xs[i] + 8, py + 17, active || hov ? Theme.TEXT : Theme.MUTED, active);
			hits.add(new Hit(xs[i], py + 14, ws[i], 14, 0, () -> { tab = c; lastTab = c; selected = null; scrollTarget = 0; query = ""; }));
		}
		Theme.fireBar(g, px + 10, py + 38, pw - 20, 1, shift, 0.35f);

		// Body: module cards (+ settings panel when one is selected)
		settingsAnim = Theme.approach(settingsAnim, selected != null ? 1 : 0, 0.25f);
		int bodyX = px + 12, bodyY = py + 46, bodyH = ph - 46 - 34;
		int settingsW = (int) (160 * settingsAnim);
		int gridW = pw - 24 - (settingsW > 0 ? settingsW + 8 : 0);
		int cols = gridW > 300 ? 3 : 2, gap = 6;
		int cw = (gridW - gap * (cols - 1)) / cols, ch = 48;
		List<Module> mods = query.isEmpty() ? Modules.in(tab) : Modules.search(query);
		int rows = (mods.size() + cols - 1) / cols;
		int contentH = rows * (ch + gap) - gap;
		scrollTarget = Math.max(0, Math.min(scrollTarget, Math.max(0, contentH - bodyH)));
		scroll = Theme.approach(scroll, scrollTarget, 0.3f);

		g.enableScissor(bodyX, bodyY, bodyX + gridW, bodyY + bodyH);
		for (int i = 0; i < mods.size(); i++) {
			Module m = mods.get(i);
			int cx = bodyX + (i % cols) * (cw + gap);
			int cy = bodyY + (i / cols) * (ch + gap) - (int) scroll;
			float rise = Math.max(0, Math.min(1, (System.currentTimeMillis() - opened - i * 35) / 220f));
			cy += (int) ((1 - Theme.easeOutBack(rise)) * 10);
			drawCard(g, m, cx, cy, cw, ch, lmx, lmy, bodyY, bodyH);
		}
		if (mods.isEmpty()) {
			String none = "No modules match \"" + query + "\"";
			g.drawString(f, none, bodyX + (gridW - f.width(none)) / 2, bodyY + bodyH / 2 - 4, Theme.MUTED, false);
		}
		g.disableScissor();

		if (settingsW > 4) drawSettings(g, bodyX + gridW + 8, bodyY, settingsW, bodyH, lmx, lmy);

		// Footer
		int fy = py + ph - 26;
		Theme.fireBar(g, px + 10, fy - 6, pw - 20, 1, shift + 0.3f, 0.25f);
		boolean canEdit = minecraft.level != null;
		String edit = canEdit ? "Edit HUD layout" : "Join a world to edit HUD";
		int ew = f.width(edit) + 20;
		boolean eh = canEdit && in(lmx, lmy, px + 12, fy, ew, 18);
		if (eh) Theme.glow(g, px + 12, fy, ew, 18, Theme.EMBER, 0.8f);
		Theme.rect(g, px + 12, fy, ew, 18, canEdit ? 0xFF000000 : 0x40FFFFFF, 4);
		if (canEdit) for (int i = 0; i < ew; i++)
			g.fill(px + 12 + i, fy + (i == 0 || i == ew - 1 ? 1 : 0), px + 13 + i, fy + 18 - (i == 0 || i == ew - 1 ? 1 : 0), Theme.flowing(i / (float) ew * 0.5f, 0.25f));
		g.drawString(f, edit, px + 22, fy + 5, canEdit ? 0xFF1A0606 : Theme.MUTED, false);
		if (canEdit) hits.add(new Hit(px + 12, fy, ew, 18, 0, () -> minecraft.setScreen(new HudEditorScreen(this))));
		// Cosmetics
		String cos = "Cosmetics";
		int cosW = f.width(cos) + 20, cosX = px + 12 + ew + 6;
		boolean cosHov = in(lmx, lmy, cosX, fy, cosW, 18);
		Theme.rect(g, cosX, fy, cosW, 18, cosHov ? 0x60FF5A1F : 0x30FF5A1F, 4);
		Theme.fireOutline(g, cosX, fy, cosW, 18, shift, cosHov ? 1f : 0.5f);
		g.drawString(f, cos, cosX + 10, fy + 5, Theme.TEXT, false);
		hits.add(new Hit(cosX, fy, cosW, 18, 0, () -> minecraft.setScreen(new WardrobeScreen(this))));
		// Friends
		int unread = dev.mikraze.hud.social.Social.unreadTotal();
		String fl = unread > 0 ? "Friends " + unread : "Friends";
		int frW = f.width(fl) + 20, frX = cosX + cosW + 6;
		boolean frHov = in(lmx, lmy, frX, fy, frW, 18);
		Theme.rect(g, frX, fy, frW, 18, frHov ? 0x60FF5A1F : 0x30FF5A1F, 4);
		Theme.fireOutline(g, frX, fy, frW, 18, shift, frHov ? 1f : 0.5f);
		g.drawString(f, fl, frX + 10, fy + 5, Theme.TEXT, false);
		hits.add(new Hit(frX, fy, frW, 18, 0, () -> minecraft.setScreen(new FriendsScreen(this))));
		// Search box
		int sx = frX + frW + 8, sw = Math.min(150, pw - ew - cosW - frW - 102);
		Theme.rect(g, sx, fy, sw, 18, query.isEmpty() ? 0x40000000 : 0x80000000, 4);
		if (!query.isEmpty()) Theme.fireOutline(g, sx, fy, sw, 18, shift, 0.7f);
		int ic = query.isEmpty() ? Theme.DIM : Theme.GOLD; // little magnifying glass
		g.fill(sx + 6, fy + 5, sx + 11, fy + 6, ic); g.fill(sx + 6, fy + 10, sx + 11, fy + 11, ic);
		g.fill(sx + 5, fy + 6, sx + 6, fy + 10, ic); g.fill(sx + 11, fy + 6, sx + 12, fy + 10, ic);
		g.fill(sx + 11, fy + 11, sx + 13, fy + 13, ic); g.fill(sx + 12, fy + 12, sx + 14, fy + 14, ic);
		boolean caret = (System.currentTimeMillis() / 500) % 2 == 0;
		String shown = query.isEmpty() ? "Type to search…" : f.plainSubstrByWidth(query, sw - 30) + (caret ? "_" : "");
		g.drawString(f, shown, sx + 17, fy + 5, query.isEmpty() ? Theme.DIM : Theme.TEXT, false);
		String done = "Done";
		int dw = f.width(done) + 20;
		int dx = px + pw - 12 - dw;
		boolean dh = in(lmx, lmy, dx, fy, dw, 18);
		Theme.rect(g, dx, fy, dw, 18, dh ? 0x40FF5A1F : 0x20FFFFFF, 4);
		g.drawString(f, done, dx + 10, fy + 5, Theme.TEXT, false);
		hits.add(new Hit(dx, fy, dw, 18, 0, this::onClose));

		g.pose().popMatrix();
		lastPop = pop;
	}

	private float lastPop = 1f;

	private void drawCard(GuiGraphics g, Module m, int x, int y, int w, int h, double mx, double my, int clipY, int clipH) {
		Font f = font;
		boolean visibleArea = my >= clipY && my < clipY + clipH;
		boolean hov = visibleArea && in(mx, my, x, y, w, h);
		boolean isSel = m == selected;
		m.anim = Theme.approach(m.anim, m.enabled ? 1 : 0, 0.22f);

		if (hov || isSel) Theme.glow(g, x, y, w, h, Theme.EMBER, isSel ? 0.9f : 0.5f);
		Theme.rect(g, x, y, w, h, hov ? Theme.CARD_HOVER : Theme.CARD, 5);
		if (m.anim > 0.01f) Theme.rect(g, x, y + 6, 2, h - 12, Theme.alpha(Theme.flowing(0, 0.3f), m.anim), 1);
		if (hov || isSel) Theme.fireOutline(g, x, y, w, h, Theme.time() * 0.2f, isSel ? 1f : 0.6f);

		g.drawString(f, m.name, x + 9, y + 8, Theme.TEXT, true);
		String desc = f.plainSubstrByWidth(m.description, w - 18);
		if (desc.length() < m.description.length()) desc = f.plainSubstrByWidth(m.description, w - 26) + "…";
		g.drawString(f, desc, x + 9, y + 21, Theme.MUTED, false);

		// toggle switch
		int sw = 20, sh = 10, sx = x + w - sw - 8, sy = y + h - sh - 7;
		Theme.rect(g, sx, sy, sw, sh, Theme.lerpColor(0x40FFFFFF, Theme.EMBER, m.anim), 5);
		if (m.anim > 0.02f) Theme.glow(g, sx, sy, sw, sh, Theme.EMBER, 0.4f * m.anim);
		int kx = sx + 1 + (int) ((sw - sh) * m.anim);
		Theme.rect(g, kx, sy + 1, sh - 2, sh - 2, 0xFFFFFFFF, 4);
		g.drawString(f, m.enabled ? "ON" : "OFF", x + 9, y + h - 15, m.enabled ? Theme.GOLD : Theme.DIM, false);

		// settings dots
		if (!m.settings.isEmpty()) {
			int dx = sx - 16;
			for (int i = 0; i < 3; i++) g.fill(dx + i * 3, sy + 4, dx + i * 3 + 2, sy + 6, isSel ? Theme.GOLD : Theme.MUTED);
			hits.add(new Hit(dx - 3, sy - 3, 14, 14, 0, () -> selected = selected == m ? null : m, clipY, clipH));
		}
		hits.add(new Hit(x, y, w, h, 1, () -> selected = selected == m ? null : m, clipY, clipH));
		hits.add(new Hit(x, y, w, h, 0, () -> { m.toggle(); if (m.enabled && m instanceof HudModule hm) hm.placeFree(); Config.save(); }, clipY, clipH));
	}

	private void drawSettings(GuiGraphics g, int x, int y, int w, int h, double mx, double my) {
		Module m = selected;
		if (m == null) return;
		Font f = font;
		g.enableScissor(x, y, x + w, y + h);
		Theme.rect(g, x, y, w, h, 0xCC160D10, 5);
		Theme.fireOutline(g, x, y, w, h, Theme.time() * 0.2f, 0.5f);
		Theme.fireText(g, m.name, x + 9, y + 8, 0.3f, true, 1f);
		g.drawString(f, "Settings", x + 9, y + 19, Theme.DIM, false);
		int cy = y + 34;
		for (Setting<?> s : m.settings) {
			g.drawString(f, s.name, x + 9, cy, Theme.TEXT, false);
			if (s instanceof BoolSetting b) {
				int sx = x + w - 28, sy = cy - 1;
				boolean on = b.get();
				Theme.rect(g, sx, sy, 20, 10, on ? Theme.EMBER : 0x40FFFFFF, 5);
				Theme.rect(g, on ? sx + 11 : sx + 1, sy + 1, 8, 8, 0xFFFFFFFF, 4);
				hits.add(new Hit(x + 4, cy - 3, w - 8, 14, 0, () -> { b.toggle(); Config.save(); }));
				cy += 18;
			} else if (s instanceof SliderSetting sl) {
				String v = sl.display();
				g.drawString(f, v, x + w - 9 - f.width(v), cy, Theme.GOLD, false);
				int bx = x + 9, bw = w - 18, by = cy + 12;
				Theme.rect(g, bx, by, bw, 4, 0x30FFFFFF, 2);
				int fill = (int) (bw * sl.fraction());
				Theme.fireBar(g, bx, by, fill, 4, Theme.time() * 0.2f, 1f);
				Theme.rect(g, bx + fill - 3, by - 2, 7, 8, 0xFFFFFFFF, 3);
				final int fbx = bx, fbw = bw;
				hits.add(new Hit(bx - 4, by - 5, bw + 8, 14, 0, () -> { dragging = sl; dragX = fbx; dragW = fbw; }));
				cy += 26;
			} else if (s instanceof ChoiceSetting c) {
				String v = "‹ " + c.display() + " ›";
				g.drawString(f, v, x + w - 9 - f.width(v), cy, Theme.GOLD, false);
				hits.add(new Hit(x + 4, cy - 3, w - 8, 14, 0, () -> { c.cycle(1); Config.save(); }));
				hits.add(new Hit(x + 4, cy - 3, w - 8, 14, 1, () -> { c.cycle(-1); Config.save(); }));
				cy += 18;
			}
		}
		if (m instanceof HudModule hm) {
			cy += 4;
			String r = "Reset position";
			boolean hov = in(mx, my, x + 9, cy, f.width(r) + 12, 16);
			Theme.rect(g, x + 9, cy, f.width(r) + 12, 16, hov ? 0x40FF5A1F : 0x20FFFFFF, 4);
			g.drawString(f, r, x + 15, cy + 4, Theme.TEXT, false);
			hits.add(new Hit(x + 9, cy, f.width(r) + 12, 16, 0, () -> { hm.resetPosition(); Config.save(); }));
		}
		g.disableScissor();
	}

	private static boolean in(double mx, double my, int x, int y, int w, int h) {
		return mx >= x && mx < x + w && my >= y && my < y + h;
	}

	private double[] local(double mx, double my) {
		return new double[] {(mx - width / 2.0) / lastPop + width / 2.0, (my - height / 2.0) / lastPop + height / 2.0};
	}

	@Override public boolean mouseClicked(MouseButtonEvent e, boolean doubleClick) {
		double[] p = local(e.x(), e.y());
		for (Hit h : hits) {
			if (h.button() == e.button() && h.contains(p[0], p[1])) {
				h.action().run();
				if (dragging != null) applyDrag(p[0]);
				return true;
			}
		}
		return super.mouseClicked(e, doubleClick);
	}

	@Override public boolean mouseDragged(MouseButtonEvent e, double dx, double dy) {
		if (dragging != null) { applyDrag(local(e.x(), e.y())[0]); return true; }
		return super.mouseDragged(e, dx, dy);
	}

	@Override public boolean mouseReleased(MouseButtonEvent e) {
		if (dragging != null) { dragging = null; Config.save(); return true; }
		return super.mouseReleased(e);
	}

	private void applyDrag(double mx) { dragging.setFraction((mx - dragX) / dragW); }

	@Override public boolean mouseScrolled(double mx, double my, double dx, double dy) {
		scrollTarget -= (float) dy * 24;
		return true;
	}

	@Override public boolean charTyped(net.minecraft.client.input.CharacterEvent e) {
		String c = e.codepointAsString();
		if (c.isEmpty() || Character.isISOControl(c.charAt(0)) || query.length() >= 24) return false;
		if (query.isEmpty() && c.isBlank()) return true;
		query += c;
		selected = null;
		scrollTarget = 0;
		return true;
	}

	@Override public boolean keyPressed(KeyEvent e) {
		int k = e.key();
		if (k == org.lwjgl.glfw.GLFW.GLFW_KEY_BACKSPACE && !query.isEmpty()) {
			query = (e.modifiers() & org.lwjgl.glfw.GLFW.GLFW_MOD_CONTROL) != 0 ? "" : query.substring(0, query.length() - 1);
			scrollTarget = 0;
			return true;
		}
		if (k == org.lwjgl.glfw.GLFW.GLFW_KEY_ESCAPE && !query.isEmpty()) { query = ""; scrollTarget = 0; return true; }
		if (MikrazeHud.MENU_KEY.matches(e)) { onClose(); return true; }
		return super.keyPressed(e);
	}

	@Override public void onClose() {
		Config.save();
		super.onClose();
	}
}
