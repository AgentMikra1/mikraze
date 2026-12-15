package dev.mikraze.hud.cosmetics;

/** Where a cosmetic goes. One item per slot. */
public enum Slot {
	CAPE("cape", "Capes"), HAT("hat", "Hats"), WINGS("wings", "Wings"), PET("pet", "Pets"),
	AURA("aura", "Auras"), TRAIL("trail", "Trails"), BADGE("badge", "Badges");

	public final String key, label;
	Slot(String key, String label) { this.key = key; this.label = label; }

	public static Slot byKey(String k) {
		for (Slot s : values()) if (s.key.equals(k)) return s;
		return null;
	}
}
