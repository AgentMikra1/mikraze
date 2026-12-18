package dev.mikraze.hud.cosmetics;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Every cosmetic Mikraze has. Ids are saved on the server, so never rename one. */
public final class Catalog {
	private Catalog() {}

	/**
	 * color: the swatch shown in the wardrobe. frames: >1 for animated capes. fps: set for HD capes (see Capes).
	 * collab: whose collection it's in ("dune"), or "" for the normal tabs.
	 */
	public record Item(String id, String name, Slot slot, int color, int frames, String symbol, int fps, String collab) {
		public boolean hd() { return fps > 0; }
	}

	public static final Map<String, Item> BY_KEY = new LinkedHashMap<>();

	private static void add(Slot s, String id, String name, int color) { add(s, id, name, color, 1, ""); }
	private static void add(Slot s, String id, String name, int color, int frames, String symbol) {
		BY_KEY.put(s.key + ":" + id, new Item(id, name, s, color, frames, symbol, 0, ""));
	}
	private static void collab(String who, Slot s, String id, String name, int color, int frames, int fps) {
		BY_KEY.put(s.key + ":" + id, new Item(id, name, s, color, frames, "", fps, who));
	}

	static {
		// Capes
		add(Slot.CAPE, "mikraze", "Mikraze", 0xFFFF7A2E);
		add(Slot.CAPE, "flame", "Living Flame", 0xFFFF5A1F, 8, "");
		add(Slot.CAPE, "ember", "Ember", 0xFFB8321C);
		add(Slot.CAPE, "sunset", "Sunset", 0xFFFF8A3D);
		add(Slot.CAPE, "lava", "Lava Flow", 0xFFFF4A10, 8, "");
		add(Slot.CAPE, "galaxy", "Galaxy", 0xFF6A2CC0, 8, "");
		add(Slot.CAPE, "rainbow", "Rainbow", 0xFF4FC3FF, 8, "");
		add(Slot.CAPE, "gold", "Gold", 0xFFE8B23A);
		add(Slot.CAPE, "royal", "Royal", 0xFF5A1F9C);
		add(Slot.CAPE, "midnight", "Midnight", 0xFF0B0F2E);
		add(Slot.CAPE, "ocean", "Ocean", 0xFF2C9BD8);
		add(Slot.CAPE, "forest", "Forest", 0xFF2E6B2B);
		add(Slot.CAPE, "cherry", "Cherry Blossom", 0xFFFFA3CC);
		add(Slot.CAPE, "ice", "Ice", 0xFFBDE7FF);
		add(Slot.CAPE, "checker", "Checker", 0xFFDDDDDD);
		add(Slot.CAPE, "shadow", "Shadow", 0xFF1D1D1D);
		// Hats
		add(Slot.HAT, "flamecrown", "Flame Crown", 0xFFFF7A2E);
		add(Slot.HAT, "crown", "Crown", 0xFFFFC23D);
		add(Slot.HAT, "halo", "Halo", 0xFFFFF1A8);
		add(Slot.HAT, "tophat", "Top Hat", 0xFF1A1A1A);
		add(Slot.HAT, "horns", "Devil Horns", 0xFFB01020);
		add(Slot.HAT, "catears", "Cat Ears", 0xFF2A2A2A);
		add(Slot.HAT, "bunny", "Bunny Ears", 0xFFF4F4F4);
		add(Slot.HAT, "party", "Party Hat", 0xFF4FC3FF);
		add(Slot.HAT, "wizard", "Wizard Hat", 0xFF5A1F9C);
		add(Slot.HAT, "viking", "Viking Helmet", 0xFF9A9A9A);
		add(Slot.HAT, "santa", "Santa Hat", 0xFFD0202A);
		add(Slot.HAT, "headphones", "Headphones", 0xFF303030);
		// Wings
		add(Slot.WINGS, "ember", "Ember Wings", 0xFFFF7A2E);
		add(Slot.WINGS, "angel", "Angel Wings", 0xFFF4F4F4);
		add(Slot.WINGS, "dragon", "Dragon Wings", 0xFF6A0E16);
		add(Slot.WINGS, "butterfly", "Butterfly", 0xFF9B5CFF);
		add(Slot.WINGS, "bat", "Bat Wings", 0xFF1A1418);
		// Pets
		add(Slot.PET, "ember", "Ember Sprite", 0xFFFF7A2E);
		add(Slot.PET, "ghost", "Ghost", 0xFFE8E8F0);
		add(Slot.PET, "slime", "Slime", 0xFF6CD24A);
		add(Slot.PET, "blaze", "Mini Blaze", 0xFFFFC23D);
		add(Slot.PET, "bee", "Bee", 0xFFFFD02A);
		// Auras (particles around you)
		add(Slot.AURA, "flames", "Flame Ring", 0xFFFF7A2E);
		add(Slot.AURA, "hearts", "Hearts", 0xFFFF4F6A);
		add(Slot.AURA, "notes", "Music", 0xFF4FC3FF);
		add(Slot.AURA, "snow", "Snowfall", 0xFFE6F6FF);
		add(Slot.AURA, "magic", "Enchanted", 0xFF9B5CFF);
		add(Slot.AURA, "sparkle", "Sparkle", 0xFFFFF1A8);
		add(Slot.AURA, "souls", "Soul Fire", 0xFF33E0E6);
		add(Slot.AURA, "cherry", "Cherry Petals", 0xFFFFA3CC);
		add(Slot.AURA, "electric", "Electric", 0xFF7FE8FF);
		// Trails (behind you while you move)
		add(Slot.TRAIL, "fire", "Fire", 0xFFFF5A1F);
		add(Slot.TRAIL, "rainbow", "Rainbow", 0xFFFF5FBF);
		add(Slot.TRAIL, "hearts", "Hearts", 0xFFFF4F6A);
		add(Slot.TRAIL, "notes", "Music", 0xFF4FC3FF);
		add(Slot.TRAIL, "portal", "Ender", 0xFF9B5CFF);
		add(Slot.TRAIL, "clouds", "Clouds", 0xFFF4F4F4);
		add(Slot.TRAIL, "totem", "Totem", 0xFFB8E85A);
		// Nametag badges (shown before your name)
		add(Slot.BADGE, "mikraze", "Mikraze", 0xFFFF7A2E, 1, "◆");
		add(Slot.BADGE, "star", "Star", 0xFFFFC23D, 1, "★");
		add(Slot.BADGE, "heart", "Heart", 0xFFFF4F6A, 1, "❤");
		add(Slot.BADGE, "crown", "Crown", 0xFFFFC23D, 1, "♛");
		add(Slot.BADGE, "sun", "Sun", 0xFFFFB13D, 1, "☀");
		add(Slot.BADGE, "bolt", "Lightning", 0xFF7FE8FF, 1, "⚡");
		add(Slot.BADGE, "music", "Music", 0xFF4FC3FF, 1, "♫");
		add(Slot.BADGE, "flower", "Flower", 0xFFFFA3CC, 1, "✿");
		add(Slot.BADGE, "skull", "Skull", 0xFFE8E8E8, 1, "☠");
		// Mikraze x Dune (its own tab)
		collab("dune", Slot.CAPE, "dune_d", "Dune", 0xFF9B4DFF, 64, 16);
		collab("dune", Slot.CAPE, "dune_seven", "Lightning 7", 0xFFB472FF, 64, 20);
		collab("dune", Slot.PET, "dune_void", "Voidling", 0xFF7A2CF0, 1, 0);
		// Mikraze x Mikra: the Blaze set (its own tab)
		collab("mikra", Slot.CAPE, "mikra_forged", "Forged M", 0xFFFF8A1F, 64, 16);
		collab("mikra", Slot.CAPE, "mikra_storm", "Ember Storm", 0xFFFF5A1F, 64, 16);
		collab("mikra", Slot.CAPE, "mikra_phoenix", "Phoenix", 0xFFFF3A14, 64, 16);
		collab("mikra", Slot.AURA, "mikra_firering", "Fire Ring", 0xFFFF6A12, 1, 0);
		collab("mikra", Slot.AURA, "mikra_vortex", "Ember Vortex", 0xFFFFC23D, 1, 0);
	}

	public static Item get(Slot s, String id) { return id == null ? null : BY_KEY.get(s.key + ":" + id); }

	/** Everything in one collab's collection. */
	public static List<Item> collab(String who) {
		List<Item> out = new ArrayList<>();
		for (Item i : BY_KEY.values()) if (i.collab().equals(who)) out.add(i);
		return out;
	}

	/** The normal items for a slot (collab items have their own tab). */
	public static List<Item> in(Slot s) {
		List<Item> out = new ArrayList<>();
		for (Item i : BY_KEY.values()) if (i.slot() == s && i.collab().isEmpty()) out.add(i);
		return out;
	}

	public static int count() { return BY_KEY.size(); }
}
