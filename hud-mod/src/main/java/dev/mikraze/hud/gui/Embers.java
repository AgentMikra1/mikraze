package dev.mikraze.hud.gui;

import dev.mikraze.hud.util.Theme;
import java.util.ArrayList;
import java.util.List;
import java.util.Random;
import net.minecraft.client.gui.GuiGraphics;

/** Little glowing squares drifting up behind the menu. */
final class Embers {
	private record E(float x, float y, float vy, float sway, float phase, float size, float life) {}
	private final List<E> list = new ArrayList<>();
	private final Random rnd = new Random();
	private long last = System.nanoTime();

	void render(GuiGraphics g, int w, int h, float alpha) {
		long now = System.nanoTime();
		float dt = Math.min(0.05f, (now - last) / 1e9f);
		last = now;
		while (list.size() < 55) list.add(spawn(w, h, list.size() < 54 && last % 2 == 0));
		for (int i = 0; i < list.size(); i++) {
			E e = list.get(i);
			float y = e.y() - e.vy() * dt;
			float ph = e.phase() + dt * 1.6f;
			if (y < -6) { list.set(i, spawn(w, h, false)); continue; }
			E n = new E(e.x(), y, e.vy(), e.sway(), ph, e.size(), e.life());
			list.set(i, n);
			float x = n.x() + (float) Math.sin(ph) * n.sway();
			float fade = Math.max(0, Math.min(1, y / h)) * n.life() * alpha;
			int c = Theme.fire(n.phase() * 0.05f);
			int s = Math.max(1, Math.round(n.size()));
			g.fill((int) x - s, (int) y - s, (int) x + s * 2, (int) y + s * 2, Theme.alpha(c, fade * 0.12f));
			g.fill((int) x, (int) y, (int) x + s, (int) y + s, Theme.alpha(c, fade * 0.9f));
		}
	}

	private E spawn(int w, int h, boolean anywhere) {
		return new E(rnd.nextFloat() * w, anywhere ? rnd.nextFloat() * h : h + 4, 10 + rnd.nextFloat() * 32,
			4 + rnd.nextFloat() * 14, rnd.nextFloat() * 6.28f, 1 + rnd.nextFloat() * 1.5f, 0.4f + rnd.nextFloat() * 0.6f);
	}
}
