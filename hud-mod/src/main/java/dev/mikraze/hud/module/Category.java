package dev.mikraze.hud.module;

public enum Category {
	HUD("HUD"), VISUAL("Visual"), GAMEPLAY("Gameplay");

	public final String label;
	Category(String label) { this.label = label; }
}
