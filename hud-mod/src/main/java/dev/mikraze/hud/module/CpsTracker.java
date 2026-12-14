package dev.mikraze.hud.module;

import java.util.ArrayDeque;

/** Counts clicks in the last second. Fed by MouseHandlerMixin. */
public final class CpsTracker {
	private CpsTracker() {}
	private static final ArrayDeque<Long> LEFT = new ArrayDeque<>(), RIGHT = new ArrayDeque<>();

	public static synchronized void click(int button) {
		if (button == 0) LEFT.add(System.currentTimeMillis());
		else if (button == 1) RIGHT.add(System.currentTimeMillis());
	}

	private static int count(ArrayDeque<Long> q) {
		long cutoff = System.currentTimeMillis() - 1000;
		while (!q.isEmpty() && q.peekFirst() < cutoff) q.pollFirst();
		return q.size();
	}

	public static synchronized int left() { return count(LEFT); }
	public static synchronized int right() { return count(RIGHT); }
}
