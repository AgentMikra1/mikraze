package dev.mikraze.hud.gui;

import com.mojang.blaze3d.platform.cursor.CursorTypes;
import dev.mikraze.hud.module.Modules;
import dev.mikraze.hud.social.Heads;
import dev.mikraze.hud.social.Social;
import dev.mikraze.hud.social.Social.Friend;
import dev.mikraze.hud.social.Social.Invite;
import dev.mikraze.hud.social.Social.Message;
import dev.mikraze.hud.util.Config;
import dev.mikraze.hud.util.Theme;
import java.time.Instant;
import java.time.LocalDate;
import java.time.ZoneId;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.components.PlayerFaceRenderer;
import net.minecraft.client.gui.screens.ConnectScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.resolver.ServerAddress;
import net.minecraft.network.chat.Component;
import net.minecraft.util.FormattedCharSequence;
import org.lwjgl.glfw.GLFW;

/** Mikraze Friends in game (O): friends, requests, invites, chat, join, invite. */
public class FriendsScreen extends Screen {
	private static final String[] MODES = {"online", "away", "dnd", "invisible"};
	private static final String[] MODE_NAMES = {"Online", "Away", "Do not disturb", "Invisible"};
	private static final DateTimeFormatter TIME = DateTimeFormatter.ofPattern("HH:mm");
	private static String draftChat = "";

	private final Screen parent;
	private final long opened = System.currentTimeMillis();
	private EditBox addBox, chatBox;
	private float listScroll, listScrollTarget, chatScroll; // chatScroll: pixels up from the bottom
	private boolean menuOpen;
	private int listContentH;

	private record Hit(int x, int y, int w, int h, Runnable action, int clipY, int clipH) {
		boolean contains(double mx, double my) {
			if (clipH > 0 && (my < clipY || my >= clipY + clipH)) return false;
			return mx >= x && mx < x + w && my >= y && my < y + h;
		}
	}
	private final List<Hit> hits = new ArrayList<>();

	public FriendsScreen(Screen parent) {
		super(Component.literal("Mikraze Friends"));
		this.parent = parent;
	}

	@Override public boolean isPauseScreen() { return false; }

	private int pw() { return Math.min(580, width - 16); }
	private int ph() { return Math.min(340, height - 16); }
	private int px() { return (width - pw()) / 2; }
	private int py() { return (height - ph()) / 2; }
	private int lw() { return Math.min(200, pw() / 2 - 20); }

	@Override protected void init() {
		int lx = px() + 10, ly = py() + 72;
		addBox = new EditBox(font, lx + 1, ly + 1, lw() - 46, 14, Component.literal("Add a friend"));
		addBox.setMaxLength(16);
		addBox.setHint(Component.literal("Add by Minecraft name").withStyle(s -> s.withColor(0x7D6660)));
		addRenderableWidget(addBox);
		int rx = lx + lw() + 10, rw = px() + pw() - 10 - rx;
		chatBox = new EditBox(font, rx + 1, py() + ph() - 23, rw - 50, 14, Component.literal("Message"));
		chatBox.setMaxLength(500);
		chatBox.setValue(draftChat);
		addRenderableWidget(chatBox);
		if (Social.openChat != null) setFocused(chatBox);
		if (Social.openChat != null && !Social.CHATS.containsKey(Social.openChat)) Social.history(Social.openChat, 0);
		if (Social.openChat != null && Social.friend(Social.openChat) != null && Social.friend(Social.openChat).unread > 0) Social.read(Social.openChat);
	}

	@Override public void renderBackground(GuiGraphics g, int mx, int my, float delta) {
		float a = Math.min(1f, (System.currentTimeMillis() - opened) / 200f);
		if (minecraft.level != null) renderBlurredBackground(g);
		else if (parent != null) parent.renderBackground(g, -1, -1, delta);
		g.fill(0, 0, width, height, Theme.alpha(0xC0060306, a));
	}

	@Override public void render(GuiGraphics g, int mx, int my, float delta) {
		hits.clear();
		// Panel first, widgets (edit boxes) on top (the background is drawn before render()).
		Font f = font;
		int px = px(), py = py(), pw = pw(), ph = ph();
		Theme.glow(g, px, py, pw, ph, Theme.EMBER, 1f);
		Theme.rect(g, px, py, pw, ph, Theme.PANEL, 6);
		Theme.fireOutline(g, px, py, pw, ph, Theme.time() * 0.15f, 0.9f);
		Theme.logo(g, px + 12, py + 10, 2, 1f);
		g.pose().pushMatrix();
		g.pose().translate(px + 34, py + 9);
		g.pose().scale(1.6f, 1.6f);
		Theme.fireText(g, "FRIENDS", 0, 0, 0.3f, true, 1f);
		g.pose().popMatrix();
		long online = Social.FRIENDS.stream().filter(x -> x.online).count();
		String sub = "online".equals(Social.state) ? online + " of " + Social.FRIENDS.size() + " online" : Social.stateMessage;
		g.drawString(f, f.plainSubstrByWidth(sub == null ? "" : sub, pw - 120), px + 110, py + 14, Theme.DIM, false);

		boolean ready = "online".equals(Social.state);
		addBox.visible = ready;
		chatBox.visible = ready && Social.friend(Social.openChat) != null;
		drawMe(g, mx, my);
		if (ready) {
			drawAdd(g, mx, my);
			drawList(g, mx, my);
		} else {
			String msg = "connecting".equals(Social.state) ? "Connecting to Mikraze…" : Social.stateMessage;
			drawWrapped(g, msg, px + 14, py + 80, lw() - 8, Theme.MUTED);
		}
		drawChat(g, mx, my);
		super.render(g, mx, my, delta); // edit boxes
		if (menuOpen) drawMenu(g, mx, my);
	}

	// ------------------------------------------------------------ left: me, add, list

	private void drawMe(GuiGraphics g, int mx, int my) {
		int x = px() + 10, y = py() + 34, w = lw();
		Theme.rect(g, x, y, w, 30, 0x50000000, 5);
		if (Social.myUuid != null) PlayerFaceRenderer.draw(g, Heads.skin(Social.myUuid, Social.myName), x + 6, y + 6, 18);
		g.drawString(font, font.plainSubstrByWidth(Social.myName == null ? minecraft.getUser().getName() : Social.myName, w - 100), x + 30, y + 11, Theme.TEXT, false);
		if (!"online".equals(Social.state)) return;
		int i = indexOf(Social.myMode);
		String mode = MODE_NAMES[i];
		int mw = font.width(mode) + 16, mxx = x + w - mw - 6, myy = y + 8;
		boolean hov = in(mx, my, mxx, myy, mw, 14);
		Theme.rect(g, mxx, myy, mw, 14, hov ? 0x50FFFFFF : 0x30FFFFFF, 7);
		g.fill(mxx + 5, myy + 5, mxx + 9, myy + 9, dotColor(Social.myMode, true));
		g.drawString(font, mode, mxx + 12, myy + 3, Theme.TEXT, false);
		if (hov) g.requestCursor(CursorTypes.POINTING_HAND);
		hits.add(new Hit(mxx, myy, mw, 14, () -> Social.setStatus(MODES[(i + 1) % MODES.length], Social.myStatus == null ? "" : Social.myStatus), 0, 0));
	}

	private void drawAdd(GuiGraphics g, int mx, int my) {
		int x = px() + 10, y = py() + 72, w = lw();
		Theme.rect(g, x, y, w - 44, 16, 0x60000000, 4);
		addBox.setX(x + 4);
		addBox.setY(y + 4);
		addBox.setBordered(false);
		int bx = x + w - 40;
		boolean hov = in(mx, my, bx, y, 40, 16);
		for (int k = 0; k < 40; k++) g.fill(bx + k, y, bx + k + 1, y + 16, Theme.flowing(k / 40f * 0.5f, 0.25f));
		g.drawString(font, "Add", bx + 11, y + 4, 0xFF1A0606, false);
		if (hov) g.requestCursor(CursorTypes.POINTING_HAND);
		hits.add(new Hit(bx, y, 40, 16, this::addFriend, 0, 0));
	}

	private void addFriend() {
		String name = addBox.getValue().trim();
		if (!name.matches("[A-Za-z0-9_]{1,16}")) return;
		Social.add(name);
		addBox.setValue("");
	}

	private void drawList(GuiGraphics g, int mx, int my) {
		int x = px() + 10, top = py() + 94, w = lw(), h = py() + ph() - 10 - top;
		listScroll = Theme.approach(listScroll, listScrollTarget, 0.3f);
		g.enableScissor(x, top, x + w, top + h);
		int y = top - (int) listScroll;
		// Invites
		if (!Social.INVITES.isEmpty()) {
			y = group(g, "INVITES", x, y);
			for (Invite inv : List.copyOf(Social.INVITES)) {
				Theme.rect(g, x, y, w, 30, 0x40FF5A1F, 5);
				PlayerFaceRenderer.draw(g, Heads.skin(inv.uuid(), inv.name()), x + 6, y + 6, 18);
				g.drawString(font, font.plainSubstrByWidth(inv.name(), w - 80), x + 30, y + 5, Theme.TEXT, false);
				g.drawString(font, font.plainSubstrByWidth(inv.server(), w - 80), x + 30, y + 17, Theme.MUTED, false);
				smallButton(g, "Join", x + w - 40, y + 8, 34, true, mx, my, () -> join(inv.server(), inv.name()), top, h);
				y += 33;
			}
		}
		if (!Social.INCOMING.isEmpty()) {
			y = group(g, "FRIEND REQUESTS", x, y);
			for (Friend r : List.copyOf(Social.INCOMING)) {
				Theme.rect(g, x, y, w, 30, 0x30FF5A1F, 5);
				PlayerFaceRenderer.draw(g, Heads.skin(r.uuid, r.name), x + 6, y + 6, 18);
				g.drawString(font, font.plainSubstrByWidth(r.name, w - 92), x + 30, y + 5, Theme.TEXT, false);
				g.drawString(font, "wants to be friends", x + 30, y + 17, Theme.MUTED, false);
				smallButton(g, "Yes", x + w - 52, y + 8, 26, true, mx, my, () -> Social.accept(r.uuid), top, h);
				smallButton(g, "x", x + w - 22, y + 8, 18, false, mx, my, () -> Social.decline(r.uuid), top, h);
				y += 33;
			}
		}
		List<Friend> playing = new ArrayList<>(), on = new ArrayList<>(), off = new ArrayList<>();
		for (Friend fr : Social.FRIENDS) (fr.inGame() ? playing : fr.online ? on : off).add(fr);
		for (Object[] grp : new Object[][]{{"PLAYING", playing}, {"ONLINE", on}, {"OFFLINE", off}}) {
			@SuppressWarnings("unchecked") List<Friend> list = (List<Friend>) grp[1];
			if (list.isEmpty()) continue;
			y = group(g, grp[0] + "  " + list.size(), x, y);
			for (Friend fr : list) {
				boolean sel = fr.uuid.equals(Social.openChat);
				boolean hov = in(mx, my, x, y, w, 28) && my >= top && my < top + h;
				Theme.rect(g, x, y, w, 28, sel ? 0x50FF5A1F : hov ? 0x20FFFFFF : 0, 5);
				if (sel) Theme.fireOutline(g, x, y, w, 28, Theme.time() * 0.2f, 0.7f);
				PlayerFaceRenderer.draw(g, Heads.skin(fr.uuid, fr.name), x + 6, y + 5, 18, fr.online ? 0xFFFFFFFF : 0x90FFFFFF);
				g.fill(x + 19, y + 18, x + 25, y + 24, 0xFF140A0E);
				g.fill(x + 20, y + 19, x + 24, y + 23, dotColor(fr.online ? fr.mode : "offline", fr.inGame()));
				g.drawString(font, font.plainSubstrByWidth(fr.name, w - 60), x + 30, y + 5, fr.online ? Theme.TEXT : Theme.MUTED, false);
				g.drawString(font, font.plainSubstrByWidth(fr.activityText(), w - 40), x + 30, y + 16, fr.inGame() ? 0xFF7CF0A0 : Theme.DIM, false);
				if (fr.unread > 0) {
					String n = fr.unread > 99 ? "99+" : String.valueOf(fr.unread);
					int bw = font.width(n) + 8;
					Theme.rect(g, x + w - bw - 5, y + 9, bw, 10, Theme.EMBER, 5);
					g.drawString(font, n, x + w - bw - 1, y + 10, 0xFF1A0606, false);
				}
				if (hov) g.requestCursor(CursorTypes.POINTING_HAND);
				hits.add(new Hit(x, y, w, 28, () -> openChat(fr.uuid), top, h));
				y += 30;
			}
		}
		if (!Social.OUTGOING.isEmpty()) {
			y = group(g, "SENT REQUESTS", x, y);
			for (Friend r : List.copyOf(Social.OUTGOING)) {
				g.drawString(font, font.plainSubstrByWidth(r.name, w - 60), x + 6, y + 5, Theme.MUTED, false);
				smallButton(g, "Cancel", x + w - 46, y + 1, 42, false, mx, my, () -> Social.cancel(r.uuid), top, h);
				y += 18;
			}
		}
		if (Social.FRIENDS.isEmpty() && Social.INCOMING.isEmpty() && Social.OUTGOING.isEmpty() && Social.INVITES.isEmpty()) {
			drawWrapped(g, "No friends yet. Type a friend's Minecraft name above (they need Mikraze too).", x + 4, y + 8, w - 8, Theme.MUTED);
			y += 40;
		}
		g.disableScissor();
		listContentH = (int) (y + listScroll - top);
		listScrollTarget = Math.max(0, Math.min(listScrollTarget, Math.max(0, listContentH - h)));
	}

	private int group(GuiGraphics g, String title, int x, int y) {
		g.pose().pushMatrix();
		g.pose().translate(x + 2, y + 4);
		g.pose().scale(0.75f, 0.75f);
		g.drawString(font, title, 0, 0, Theme.DIM, false);
		g.pose().popMatrix();
		return y + 13;
	}

	private void smallButton(GuiGraphics g, String label, int x, int y, int w, boolean hot, int mx, int my, Runnable action, int clipY, int clipH) {
		boolean hov = in(mx, my, x, y, w, 14) && (clipH == 0 || (my >= clipY && my < clipY + clipH));
		if (hot) for (int k = 0; k < w; k++) g.fill(x + k, y, x + k + 1, y + 14, Theme.flowing(k / (float) w * 0.5f, hov ? 0.4f : 0.2f));
		else Theme.rect(g, x, y, w, 14, hov ? 0x50FFFFFF : 0x28FFFFFF, 4);
		g.drawString(font, label, x + (w - font.width(label)) / 2, y + 3, hot ? 0xFF1A0606 : Theme.TEXT, false);
		if (hov) g.requestCursor(CursorTypes.POINTING_HAND);
		hits.add(new Hit(x, y, w, 14, action, clipY, clipH));
	}

	// ------------------------------------------------------------ right: chat

	private void drawChat(GuiGraphics g, int mx, int my) {
		int rx = px() + 10 + lw() + 10, ry = py() + 34, rw = px() + pw() - 10 - rx, rh = py() + ph() - 10 - ry;
		Theme.rect(g, rx, ry, rw, rh, 0x40000000, 6);
		Friend fr = Social.friend(Social.openChat);
		if (fr == null) {
			int cy = ry + rh / 2 - 20;
			Theme.logo(g, rx + rw / 2 - 7, cy - 22, 2, 1f);
			String t = Social.FRIENDS.isEmpty() ? "Add friends to chat and play together" : "Pick a friend to chat, see where they play and join them";
			drawWrappedCentered(g, t, rx + rw / 2, cy + 2, rw - 40, Theme.MUTED);
			return;
		}
		// Header
		PlayerFaceRenderer.draw(g, Heads.skin(fr.uuid, fr.name), rx + 8, ry + 7, 22);
		g.drawString(font, fr.name, rx + 36, ry + 7, Theme.TEXT, true);
		String act = fr.activityText() + (fr.online && fr.activity.mc != null ? "  ·  " + fr.activity.mc : "");
		g.drawString(font, font.plainSubstrByWidth(act, rw - 150), rx + 36, ry + 19, fr.inGame() ? 0xFF7CF0A0 : Theme.MUTED, false);
		int bx = rx + rw - 8;
		bx -= 16;
		smallButton(g, "...", bx, ry + 10, 16, false, mx, my, () -> menuOpen = !menuOpen, 0, 0);
		boolean onServer = "server".equals(Social.myActivity.kind) && minecraft.getCurrentServer() != null;
		if (onServer && fr.online) {
			bx -= 46;
			smallButton(g, "Invite", bx, ry + 10, 42, false, mx, my, () -> Social.invite(fr.uuid), 0, 0);
		}
		var here = minecraft.getCurrentServer();
		if (fr.joinable() && (here == null || !here.ip.equalsIgnoreCase(fr.activity.server))) {
			bx -= 40;
			smallButton(g, "Join", bx, ry + 10, 36, true, mx, my, () -> join(fr.activity.server, fr.name), 0, 0);
		}
		g.fill(rx + 6, ry + 34, rx + rw - 6, ry + 35, 0x30FF7A2E);
		// Messages, bottom up
		int top = ry + 38, bottom = ry + rh - 28, maxW = (int) (rw * 0.7f);
		List<Message> msgs = Social.CHATS.getOrDefault(fr.uuid, List.of());
		g.enableScissor(rx + 2, top, rx + rw - 2, bottom);
		int y = bottom - 4 + (int) chatScroll;
		LocalDate lastDay = null;
		int totalH = 0;
		for (int i = msgs.size() - 1; i >= 0; i--) {
			Message m = msgs.get(i);
			boolean mine = m.from().equals(Social.myUuid);
			List<FormattedCharSequence> lines = font.split(Component.literal(m.text()), maxW - 12);
			int bw = 0;
			for (FormattedCharSequence l : lines) bw = Math.max(bw, font.width(l));
			bw += 12;
			int bh = lines.size() * 10 + 6;
			y -= bh + 12;
			totalH += bh + 12;
			int bxx = mine ? rx + rw - 8 - bw : rx + 8;
			if (mine) for (int k = 0; k < bw; k++) g.fill(bxx + k, y, bxx + k + 1, y + bh, Theme.flowing(0.25f + k / (float) bw * 0.2f, 0.1f) & (m.pending() ? 0x90FFFFFF : 0xFFFFFFFF));
			else Theme.rect(g, bxx, y, bw, bh, 0x30FFFFFF, 5);
			int ly = y + 4;
			for (FormattedCharSequence l : lines) {
				g.drawString(font, l, bxx + 6, ly, mine ? 0xFF1A0606 : Theme.TEXT, false);
				ly += 10;
			}
			String time = TIME.format(Instant.ofEpochMilli(m.ts()).atZone(ZoneId.systemDefault()));
			g.pose().pushMatrix();
			g.pose().translate(mine ? bxx + bw - font.width(time) * 0.7f : bxx + 2, y + bh + 2);
			g.pose().scale(0.7f, 0.7f);
			g.drawString(font, time, 0, 0, Theme.DIM, false);
			g.pose().popMatrix();
			LocalDate day = Instant.ofEpochMilli(m.ts()).atZone(ZoneId.systemDefault()).toLocalDate();
			if (lastDay != null && !day.equals(lastDay)) {
				// (days are drawn between groups when scrolling back; kept simple)
			}
			lastDay = day;
			if (y < top - 400) break;
		}
		if (msgs.isEmpty()) g.drawCenteredString(font, "Say hi to " + fr.name + "!", rx + rw / 2, (top + bottom) / 2, Theme.MUTED);
		else if (Boolean.TRUE.equals(Social.CHAT_MORE.get(fr.uuid)) && y > top - 20) {
			g.drawCenteredString(font, "Scroll up for older messages", rx + rw / 2, y - 12, Theme.DIM);
		}
		g.disableScissor();
		chatScroll = Math.max(0, Math.min(chatScroll, Math.max(0, totalH - (bottom - top) + 20)));
		// Compose
		int cy = ry + rh - 24;
		Theme.rect(g, rx + 4, cy, rw - 54, 18, 0x60000000, 4);
		chatBox.setX(rx + 9);
		chatBox.setY(cy + 5);
		chatBox.setWidth(rw - 64);
		chatBox.setBordered(false);
		if (chatBox.getValue().isEmpty() && !chatBox.isFocused())
			g.drawString(font, "Message " + fr.name + "…", rx + 9, cy + 5, Theme.DIM, false);
		smallButton(g, "Send", rx + rw - 46, cy + 2, 42, true, mx, my, this::sendChat, 0, 0);
	}

	private void drawMenu(GuiGraphics g, int mx, int my) {
		Friend fr = Social.friend(Social.openChat);
		if (fr == null) { menuOpen = false; return; }
		int rx = px() + 10 + lw() + 10, rw = px() + pw() - 10 - rx;
		int w = 110, x = rx + rw - 8 - w, y = py() + 34 + 28;
		Theme.rect(g, x, y, w, 40, 0xF0140A0E, 5);
		Theme.fireOutline(g, x, y, w, 40, Theme.time() * 0.2f, 0.6f);
		String[] items = {"Remove friend", "Block " + fr.name};
		for (int i = 0; i < 2; i++) {
			int iy = y + 4 + i * 16;
			boolean hov = in(mx, my, x, iy, w, 16);
			if (hov) g.fill(x + 2, iy, x + w - 2, iy + 16, 0x30FFFFFF);
			g.drawString(font, font.plainSubstrByWidth(items[i], w - 12), x + 6, iy + 4, i == 1 ? 0xFFFF7A8A : Theme.TEXT, false);
			final int k = i;
			hits.add(0, new Hit(x, iy, w, 16, () -> {
				menuOpen = false;
				if (k == 0) Social.remove(fr.uuid);
				else Social.block(fr.uuid);
				Social.openChat = null;
			}, 0, 0));
		}
	}

	// ------------------------------------------------------------ actions

	private void openChat(String uuid) {
		Social.openChat = uuid;
		chatScroll = 0;
		menuOpen = false;
		if (!Social.CHATS.containsKey(uuid)) Social.history(uuid, 0);
		Friend f = Social.friend(uuid);
		if (f != null && f.unread > 0) Social.read(uuid);
		setFocused(chatBox);
		chatBox.setFocused(true);
	}

	private void sendChat() {
		String text = chatBox.getValue().trim();
		if (text.isEmpty() || Social.openChat == null) return;
		if (Social.sendMessage(Social.openChat, text)) {
			chatBox.setValue("");
			chatScroll = 0;
		} else {
			dev.mikraze.hud.social.FriendToast.info("Not sent", "You're not connected to Mikraze right now");
		}
	}

	/** Leave the current world/server (if any) and join a friend's server. */
	public static void join(String server, String who) {
		Minecraft mc = Minecraft.getInstance();
		if (server == null || server.isBlank() || "realms".equals(server)) return;
		ServerData cur = mc.getCurrentServer();
		if (cur != null && cur.ip.equalsIgnoreCase(server)) {
			dev.mikraze.hud.social.FriendToast.info("Already there", "You're on " + server + " too");
			mc.setScreen(null);
			return;
		}
		if (mc.level != null) {
			boolean local = mc.isLocalServer();
			mc.level.disconnect(Component.literal("Joining " + who));
			if (local) mc.disconnectWithSavingScreen();
			else mc.disconnectWithProgressScreen();
		}
		ConnectScreen.startConnecting(new MikrazeTitleScreen(), mc, ServerAddress.parseString(server),
			new ServerData(who + "'s server", server, ServerData.Type.OTHER), false, null);
	}

	// ------------------------------------------------------------ input

	@Override public boolean mouseClicked(MouseButtonEvent e, boolean dbl) {
		if (e.button() == 0) {
			for (Hit h : List.copyOf(hits)) {
				if (h.contains(e.x(), e.y())) {
					h.action().run();
					return true;
				}
			}
			if (menuOpen) { menuOpen = false; return true; }
			if (!in(e.x(), e.y(), px(), py(), pw(), ph())) { onClose(); return true; }
		}
		return super.mouseClicked(e, dbl);
	}

	@Override public boolean mouseScrolled(double mx, double my, double dx, double dy) {
		if (mx < px() + 10 + lw() + 5) listScrollTarget -= (float) dy * 24;
		else {
			chatScroll += (float) dy * 24;
			Friend f = Social.friend(Social.openChat);
			List<Message> msgs = f == null ? null : Social.CHATS.get(f.uuid);
			// Near the top: ask for older messages.
			if (dy > 0 && msgs != null && !msgs.isEmpty() && Boolean.TRUE.equals(Social.CHAT_MORE.get(f.uuid)) && chatScroll > 200) {
				Social.CHAT_MORE.put(f.uuid, false);
				Social.history(f.uuid, msgs.get(0).id());
			}
		}
		return true;
	}

	@Override public boolean keyPressed(KeyEvent e) {
		int k = e.key();
		if (k == GLFW.GLFW_KEY_ENTER || k == GLFW.GLFW_KEY_KP_ENTER) {
			if (chatBox.isFocused()) { sendChat(); return true; }
			if (addBox.isFocused()) { addFriend(); return true; }
		}
		// O closes the screen again (unless you're typing).
		if (dev.mikraze.hud.MikrazeHud.FRIENDS_KEY.matches(e) && !chatBox.isFocused() && !addBox.isFocused()) { onClose(); return true; }
		return super.keyPressed(e);
	}

	@Override public void onClose() {
		draftChat = chatBox.getValue();
		Config.save();
		minecraft.setScreen(parent);
	}

	// ------------------------------------------------------------ helpers

	private static int indexOf(String mode) {
		for (int i = 0; i < MODES.length; i++) if (MODES[i].equals(mode)) return i;
		return 0;
	}

	private static int dotColor(String mode, boolean inGame) {
		return switch (mode == null ? "offline" : mode) {
			case "online" -> inGame ? 0xFF34E07A : 0xFF34C759;
			case "away" -> Theme.GOLD;
			case "dnd" -> 0xFFFF2D55;
			case "invisible", "offline" -> 0xFF5A4A46;
			default -> 0xFF5A4A46;
		};
	}

	private void drawWrapped(GuiGraphics g, String text, int x, int y, int w, int color) {
		if (text == null) return;
		for (FormattedCharSequence l : font.split(Component.literal(text), w)) {
			g.drawString(font, l, x, y, color, false);
			y += 10;
		}
	}

	private void drawWrappedCentered(GuiGraphics g, String text, int cx, int y, int w, int color) {
		for (FormattedCharSequence l : font.split(Component.literal(text), w)) {
			g.drawString(font, l, cx - font.width(l) / 2, y, color, false);
			y += 10;
		}
	}

	private static boolean in(double mx, double my, int x, int y, int w, int h) { return mx >= x && mx < x + w && my >= y && my < y + h; }
}
