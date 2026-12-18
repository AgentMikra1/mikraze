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
import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.client.renderer.entity.state.LivingEntityRenderState;
import net.minecraft.network.chat.Component;
import org.joml.Quaternionf;
import org.joml.Vector3f;

/** Pick your cape, hat, wings, pet, aura, trail, badge and emote wheel. */
public class WardrobeScreen extends Screen {
	private enum Tab { CAPE, HAT, WINGS, PET, AURA, TRAIL, BADGE, EMOTES, DUNE, MIKRA }
	/** The tabs in the row; each collab has its own button in the header. */
	private static final Tab[] ROW = {Tab.CAPE, Tab.HAT, Tab.WINGS, Tab.PET, Tab.AURA, Tab.TRAIL, Tab.BADGE, Tab.EMOTES};

	/** A collab collection: its tab, catalogue key, header button, banner text and colours. */
	private record Collab(Tab tab, String key, String button, char glyph, String title, String blurb,
		int main, int light, int deep, int panel, int card, int cardHover, int btnOn, int btnHover, int btnOff, int banner, int text, int dim) {}
	private static final Collab DUNE = new Collab(Tab.DUNE, "dune", "DUNE", 'D', "MIKRAZE × DUNE", "The Dune collection: pick a cape and take the Voidling along",
		0xFF9B4DFF, 0xFFD9ADFF, 0xFF4A1C96, 0xF00C0716, 0xFF170A2E, 0xFF2A1250, 0xFF7A2CF0, 0xFF3A1672, 0xFF241046, 0xFF1A0A36, 0xFFF0E0FF, 0xFF9A82B8);
	private static final Collab MIKRA = new Collab(Tab.MIKRA, "mikra", "MIKRA", 'M', "MIKRAZE × MIKRA", "The Blaze set: three burning capes and two fire auras",
		0xFFFF6A1F, 0xFFFFD27A, 0xFF8A1A06, 0xF0140806, 0xFF241008, 0xFF3A180A, 0xFFE8420C, 0xFF4A1C0A, 0xFF2C1008, 0xFF2A0E06, 0xFFFFF0DC, 0xFFC09070);
	private static final Collab[] COLLABS = {MIKRA, DUNE};
	private static final int VIOLET = 0xFF9B4DFF, LILAC = 0xFFD9ADFF;
	private static Collab collabOf(Tab t) { for (Collab c : COLLABS) if (c.tab() == t) return c; return null; }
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
		Collab col = collabOf(tab);
		boolean dune = col != null;
		Theme.glow(g, px, py, pw, ph, dune ? col.main() : Theme.EMBER, 1f);
		Theme.rect(g, px, py, pw, ph, dune ? col.panel() : Theme.PANEL, 6);
		if (dune) collabOutline(g, col, px, py, pw, ph, 0.9f);
		else Theme.fireOutline(g, px, py, pw, ph, Theme.time() * 0.15f, 0.9f);

		// Header
		Theme.logo(g, px + 12, py + 11, 2, 1f);
		g.pose().pushMatrix();
		g.pose().translate(px + 34, py + 10);
		g.pose().scale(1.6f, 1.6f);
		Theme.fireText(g, "COSMETICS", 0, 0, 0.3f, true, 1f);
		g.pose().popMatrix();
		g.drawString(f, Catalog.count() + " items  ·  " + Emotes.ALL.size() + " emotes", px + 34, py + 26, Theme.DIM, false);
		int right = px + pw - 12;
		for (Collab c : COLLABS) right = collabButton(g, c, right, py + 11, mx, my) - 6;

		// Preview
		int prevW = Math.min(140, pw / 3), prevX = px + 10, prevY = py + 42, prevH = ph - 42 - 34;
		Theme.rect(g, prevX, prevY, prevW, prevH, 0x60000000, 5);
		drawPreview(g, prevX, prevY, prevW, prevH, mx, my);

		// Tabs
		int bodyX = prevX + prevW + 10, bodyW = px + pw - 10 - bodyX;
		Tab[] tabs = ROW;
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
		if (dune) tabX = -1;
		else {
			int sel = tab.ordinal();
			if (tabX < 0) { tabX = xs[sel]; tabW = ws[sel]; }
			tabX = Theme.approach(tabX, xs[sel], 0.25f);
			tabW = Theme.approach(tabW, ws[sel], 0.25f);
		}
		Theme.rect(g, bodyX - 2, ty - 2, Math.min(bodyW + 4, tx - bodyX + 2), 18, 0x80000000, 5);
		if (!dune) for (int i = 0; i < (int) tabW; i++)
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
		if (dune) {
			collabBanner(g, col, bodyX, gridY, bodyW);
			gridY += 30;
			gridH -= 30;
		}
		int nItems = dune ? Catalog.collab(col.key()).size() : 0;
		int cols = dune ? Math.min(nItems, 5) : Math.max(2, bodyW / 100), gap = 5;
		int cw = (bodyW - gap * (cols - 1)) / cols, ch = dune ? Math.max(96, Math.min(gridH, (cw - 22) * 8 / 5 + 38)) : 38;
		List<Object> items = new ArrayList<>();
		if (dune) items.addAll(Catalog.collab(col.key()));
		else if (tab == Tab.EMOTES) items.addAll(Emotes.list());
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
			else if (dune) collabCard(g, col, (Catalog.Item) items.get(i), cx, cy, cw, ch, mx, my, visible);
			else itemCard(g, (Catalog.Item) items.get(i), cx, cy, cw, ch, mx, my, visible);
		}
		g.disableScissor();
		if (contentH > gridH) {
			int barH = Math.max(14, gridH * gridH / contentH);
			int barY = gridY + (int) ((gridH - barH) * (scroll / Math.max(1, contentH - gridH)));
			Theme.rect(g, bodyX + bodyW + 3, barY, 2, barH, dune ? Theme.alpha(col.main(), 0.5f) : 0x80FF7A2E, 1);
		}

		// Footer
		int fy = py + ph - 26;
		if (dune) g.fill(px + 10, fy - 6, px + pw - 10, fy - 5, Theme.alpha(col.main(), 0.25f));
		else Theme.fireBar(g, px + 10, fy - 6, pw - 20, 1, Theme.time() * 0.15f + 0.3f, 0.25f);
		String hint = tab == Tab.EMOTES
			? "Click to try it  ·  right-click to put it on your wheel (hold " + MikrazeHud.EMOTE_KEY.getTranslatedKeyMessage().getString() + " in game)"
			: CosmeticsNet.status();
		String shown = f.plainSubstrByWidth(hint, pw - 90);
		if (shown.length() < hint.length()) shown = f.plainSubstrByWidth(hint, pw - 96) + "…";
		g.drawString(f, shown, px + 14, fy + 5, tab == Tab.EMOTES ? Theme.MUTED : CosmeticsNet.canShare() ? Theme.MUTED : Theme.GOLD, false);
		String done = "Done";
		int dw = f.width(done) + 20, dx = px + pw - 12 - dw;
		boolean dh = in(mx, my, dx, fy, dw, 18);
		Theme.rect(g, dx, fy, dw, 18, dh ? dune ? Theme.alpha(col.main(), 0.25f) : 0x40FF5A1F : 0x20FFFFFF, 4);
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
			Capes.draw(g, item, ix + 2, iy, 14, 28);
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
		hits.add(new Hit(x, y, w, h, 0, () -> wear(s, item == null || on ? null : item.id()), clipY, clipH));
	}

	private void wear(Slot s, String id) {
		if (id == null) Wardrobe.MINE.remove(s);
		else Wardrobe.MINE.put(s, id);
		changed = true;
		if (s == Slot.CAPE || s == Slot.WINGS) spinTarget = 20; // show the back
		else if (s == Slot.HAT || s == Slot.BADGE || s == Slot.PET) spinTarget = 200;
	}

	// ------------------------------------------------------------ Mikraze x Dune

	private static int shimmer(Collab c, float p) {
		float k = 0.5f + 0.5f * (float) Math.sin(p * Math.PI * 2);
		return Theme.lerpColor(c.deep(), c.light(), k);
	}

	private static void collabOutline(GuiGraphics g, Collab c, int x, int y, int w, int h, float alpha) {
		float t = Theme.time() * 0.2f;
		for (int i = 2; i < w - 2; i += 3) {
			int n = Math.min(3, w - 2 - i);
			g.fill(x + i, y, x + i + n, y + 1, Theme.alpha(shimmer(c, i / (float) w - t), alpha));
			g.fill(x + i, y + h - 1, x + i + n, y + h, Theme.alpha(shimmer(c, 0.5f - i / (float) w - t), alpha));
		}
		g.fill(x, y + 2, x + 1, y + h - 2, Theme.alpha(shimmer(c, -t), alpha));
		g.fill(x + w - 1, y + 2, x + w, y + h - 2, Theme.alpha(shimmer(c, 1 - t), alpha));
		for (int cx : new int[] {x + 1, x + w - 2}) for (int cy : new int[] {y + 1, y + h - 2}) g.fill(cx, cy, cx + 1, cy + 1, Theme.alpha(shimmer(c, -t), alpha));
	}

	/** A collab's tab button, right-aligned at `right`. Returns its left edge. */
	private int collabButton(GuiGraphics g, Collab c, int right, int y, int mx, int my) {
		String l = c.button();
		int w = font.width(l) + 28, h = 18, x = right - w;
		boolean on = tab == c.tab(), hov = in(mx, my, x, y, w, h);
		float breath = 0.5f + 0.5f * (float) Math.sin(Theme.time() * 1.57f);
		Theme.glow(g, x, y, w, h, c.main(), on ? 0.9f : hov ? 0.8f : 0.2f + 0.4f * breath);
		Theme.rect(g, x, y, w, h, on ? c.btnOn() : hov ? c.btnHover() : c.btnOff(), 5);
		collabOutline(g, c, x, y, w, h, 1f);
		glyph(g, c.glyph(), x + 6, y + 4, 2, on ? 0xFFFFFFFF : Theme.lerpColor(c.main(), c.light(), breath));
		g.drawString(font, l, x + 20, y + 5, on ? 0xFFFFFFFF : c.light(), false);
		if (hov) g.requestCursor(CursorTypes.POINTING_HAND);
		hits.add(new Hit(x, y, w, h, 0, () -> { tab = c.tab(); lastTab = c.tab(); scrollTarget = 0; }));
		return x;
	}

	/** A tiny pixel letter (D or M), 5 rows tall. */
	private static void glyph(GuiGraphics g, char ch, int x, int y, int px, int c) {
		String[] rows = ch == 'M' ? new String[] {"#...#", "##.##", "#.#.#", "#...#", "#...#"} : new String[] {"###.", "#..#", "#..#", "#..#", "###."};
		if (ch == 'M') x -= px / 2;
		for (int r = 0; r < rows.length; r++)
			for (int k = 0; k < rows[r].length(); k++)
				if (rows[r].charAt(k) == '#') g.fill(x + k * px, y + r * px, x + (k + 1) * px, y + (r + 1) * px, c);
	}

	private static void dGlyph(GuiGraphics g, int x, int y, int px, int c) { glyph(g, 'D', x, y, px, c); }

	private void collabBanner(GuiGraphics g, Collab c, int x, int y, int w) {
		Theme.rect(g, x, y, w, 25, c.banner(), 5);
		g.enableScissor(x + 2, y, x + w - 2, y + 25);
		float t = Theme.time();
		if (c == DUNE) {
			for (int k = 0; k < 4; k++) // dunes drifting by
				for (int i = 0; i < w; i += 2) {
					int top = y + 9 + k * 4 + (int) Math.round(3.2 * Math.sin(i * (0.026 + k * 0.006) + t * (0.25 + 0.12 * k) + k * 1.7));
					g.fill(x + i, top, x + i + 2, y + 25, 0x28000000 | Theme.lerpColor(0xFF7A2CF0, 0xFF2A0C5C, k / 3f) & 0xFFFFFF);
				}
		} else {
			for (int i = 0; i < w; i += 2) { // flames licking up along the bottom
				double f = Math.sin(i * 0.11 + t * 3.1) * 0.5 + Math.sin(i * 0.047 - t * 1.7) * 0.5;
				int top = y + 13 + (int) Math.round(6 * (0.5 - 0.5 * f) + 2 * Math.sin(t * 9 + i));
				g.fill(x + i, top, x + i + 2, y + 25, 0x30FF4A12);
				g.fill(x + i, top + 4, x + i + 2, y + 25, 0x30FFA030);
			}
		}
		g.disableScissor();
		g.drawString(font, c.title(), x + 9, y + 4, c.text(), true);
		g.drawString(font, fit(c.blurb(), w - 18), x + 9, y + 14, c.light(), false);
	}

	private void collabCard(GuiGraphics g, Collab c, Catalog.Item item, int x, int y, int w, int h, int mx, int my, boolean visible) {
		Slot s = item.slot();
		boolean on = item.id().equals(Wardrobe.MINE.get(s)), hov = visible && in(mx, my, x, y, w, h);
		Theme.rect(g, x, y, w, h, hov ? c.cardHover() : c.card(), 5);
		if (on || hov) collabOutline(g, c, x, y, w, h, on ? 1f : 0.5f);
		int artH = h - 34, artW = Math.min(w - 12, artH * 5 / 8);
		if (s == Slot.CAPE) {
			int ax = x + (w - artW) / 2;
			Theme.glow(g, ax, y + 6, artW, artH, c.main(), hov || on ? 0.8f : 0.4f);
			Capes.draw(g, item, ax, y + 6, artW, artH);
		} else if (s == Slot.AURA) aura(g, item.id(), x + w / 2f, y + 6 + artH / 2f, Math.min(w - 8, artH));
		else voidling(g, x + w / 2f, y + 6 + artH / 2f, Math.min(w, artH) / 15f);
		String kind = s == Slot.CAPE ? (w > 90 ? "Animated cape" : "Cape") : s == Slot.AURA ? "Aura" : "Pet";
		g.drawCenteredString(font, fit(item.name(), w - 2), x + w / 2, y + h - 23, c.text());
		g.drawCenteredString(font, fit(on ? "Wearing" : kind, w - 8), x + w / 2, y + h - 12, on ? c.light() : c.dim());
		if (hov) g.requestCursor(CursorTypes.POINTING_HAND);
		hits.add(new Hit(x, y, w, h, 0, () -> wear(s, on ? null : item.id()), clipY, clipH));
	}

	/** A flat preview of a Mikra aura: a little figure with the fire ring or the ember spiral. */
	private static void aura(GuiGraphics g, String id, float cx, float cy, int size) {
		float t = Theme.time(), u = size / 64f;
		int fx = Math.round(cx), feet = Math.round(cy + 26 * u);
		// the figure
		int bw = Math.round(8 * u), hh = Math.round(8 * u), bh = Math.round(12 * u), lh = Math.round(12 * u);
		boolean ring = id.equals("mikra_firering");
		java.util.function.Consumer<Boolean> fx2 = front -> {
			if (ring) {
				for (int k = 0; k < 28; k++) {
					double a = k * Math.PI * 2 / 28 + t * 0.9;
					if (Math.sin(a) > 0 != front) continue;
					float x = cx + (float) Math.cos(a) * 20 * u, y = feet + (float) Math.sin(a) * 4 * u;
					float hgt = (0.55f + 0.45f * (float) Math.sin(t * 6 + k * 1.7)) * 12 * u;
					for (int sIdx = 0; sIdx < 5; sIdx++) {
						float f = sIdx / 4f, sz = Math.max(1, (1 - f * 0.7f) * 2.2f * u);
						int col = f < 0.25f ? 0xFFFFE9A0 : f < 0.5f ? 0xFFFFA030 : f < 0.75f ? 0xFFFF5A12 : 0xFFB01806;
						float yy = y - f * hgt;
						g.fill(Math.round(x - sz), Math.round(yy - sz), Math.round(x + sz), Math.round(yy + sz), Theme.alpha(col, 1 - f * 0.6f));
					}
				}
			} else {
				for (int k = 0; k < 60; k++) {
					float ph = ((k * 37) % 60) / 60f, p = (t * 0.32f + ph) % 1f;
					double a = (p * 1.6 + k * 0.29) * Math.PI * 2;
					if (Math.sin(a) > 0 != front) continue;
					float rad = (24 - 11 * p) * u, x = cx + (float) Math.cos(a) * rad, y = feet - p * 62 * u + (float) Math.sin(a) * 7 * u;
					float life = (float) Math.sin(Math.PI * p), sz = Math.max(1, (0.6f + 1.2f * life) * u);
					int col = k % 3 == 0 ? 0xFFFFF0C8 : k % 3 == 1 ? 0xFFFFC23D : 0xFFFF8A1F;
					g.fill(Math.round(x - sz), Math.round(y - sz), Math.round(x + sz), Math.round(y + sz), Theme.alpha(col, life));
				}
			}
		};
		fx2.accept(false);
		int top = feet - lh - bh - hh;
		g.fill(fx - bw / 2, top, fx + bw / 2, top + hh, 0xFF3A2A22);
		g.fill(fx - bw / 2, top + hh, fx + bw / 2, top + hh + bh, 0xFF2A1A14);
		g.fill(fx - bw, top + hh, fx - bw / 2, top + hh + bh, 0xFF3A2A22);
		g.fill(fx + bw / 2, top + hh, fx + bw, top + hh + bh, 0xFF3A2A22);
		g.fill(fx - bw / 2, top + hh + bh, fx + bw / 2, feet, 0xFF1E1410);
		fx2.accept(true);
	}

	/** A flat portrait of the Voidling; k is the size of one of its pixels. */
	private static void voidling(GuiGraphics g, float cx, float cy, float k) {
		float t = Theme.time(), breath = 0.5f + 0.5f * (float) Math.sin(t * 1.57f);
		var m = g.pose();
		m.pushMatrix();
		m.translate(cx, cy + 0.5f * k * (float) Math.sin(t * 2.2f));
		m.scale(k / 4, k / 4); // quarter pixels
		for (int i = 4; i >= 1; i--) Theme.rect(g, -12 - i * 3, -12 - i * 3, 24 + i * 6, 24 + i * 6, Theme.alpha(VIOLET, 0.05f + 0.05f * breath), 8);
		for (int i = 0; i < 16; i++) ring(g, i, t, false);
		for (int i = 0; i < 3; i++) for (int q = 0; q < 5; q++) { // wisps
			int sway = (int) Math.round(q * 0.7 * Math.sin(t * 2.6 - q * 0.75 + i)), sz = 5 - q;
			g.fill(-8 + i * 7 + sway, 11 + q * 3, -8 + i * 7 + sway + sz, 14 + q * 3, Theme.alpha(Theme.lerpColor(0xFF2E1256, 0xFFB066FF, q / 4f), 1 - q * 0.15f));
		}
		for (int s = -1; s <= 1; s += 2) { // horns
			box(g, s * 5, -17, s * 11, -9, 0xFF3A1672);
			box(g, s * 9, -20, s * 13, -15, 0xFF4A1C96);
			box(g, s * 10, -24, s * 14, -20, 0xFF7A35E0);
			box(g, s * 11, -27, s * 13, -24, LILAC);
		}
		Theme.rect(g, -12, -12, 24, 24, 0xFF1D0B33, 4);
		Theme.rect(g, -10, -10, 20, 20, 0xFF12061F, 3);
		boolean blink = t % 4.6f < 0.16f;
		for (int s = -1; s <= 1; s += 2) {
			box(g, s * 2, blink ? -4 : -7, s * 7, blink ? -3 : -1, 0xFFB566FF);
			if (!blink) { box(g, s * 3, -6, s * 6, -2, 0xFFFBF2FF); box(g, s * 5, -8, s * 8, -6, 0xFFB566FF); }
		}
		dGlyph(g, -3, 2, 1, Theme.alpha(0xFFE2B8FF, 0.45f + 0.55f * breath));
		for (int i = 0; i < 16; i++) ring(g, i, t, true);
		m.popMatrix();
	}

	private static void ring(GuiGraphics g, int i, float t, boolean front) {
		double a = i / 16.0 * Math.PI * 2 + t * 0.9;
		if (Math.sin(a) > 0 != front) return;
		int x = (int) Math.round(Math.cos(a) * 21), y = (int) Math.round(Math.sin(a) * 6 + Math.cos(a) * 4), r = i % 4 == 0 ? 2 : 1;
		g.fill(x - r, y - r, x + r, y + r, i % 4 == 0 ? LILAC : 0xB0A04DFF);
	}

	private static void box(GuiGraphics g, int x0, int y0, int x1, int y1, int c) { g.fill(Math.min(x0, x1), y0, Math.max(x0, x1), y1, c); }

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
				Capes.draw(g, cape, x + (w - cw) / 2, y + 20, cw, chh);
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
