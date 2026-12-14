package dev.mikraze.hud.module;

public enum Category {
	HUD("HUD"), COMBAT("Combat"), VISUAL("Visual"), WORLD("World"), GAMEPLAY("Gameplay");

	public final String label;
	Category(String label) { this.label = label; }
}
