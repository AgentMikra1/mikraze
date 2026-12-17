package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;

/** Settings for Mikraze cosmetics (what you see; your outfit is picked in the wardrobe). */
public class CosmeticsModule extends Module {
	public final BoolSetting showOthers = add(new BoolSetting("others", "Show other players'", true));
	public final BoolSetting showOwn = add(new BoolSetting("own", "Show your own", true));
	public final BoolSetting wavyCapes = add(new BoolSetting("wavy", "Wavy capes", true));
	public final BoolSetting particles = add(new BoolSetting("particles", "Auras and trails", true));
	public final BoolSetting tabLogo = add(new BoolSetting("tablogo", "Mikraze logo in tab list", true));
	public final BoolSetting emoteCamera = add(new BoolSetting("emotecam", "Third person while emoting", true));

	public CosmeticsModule() {
		super("cosmetics", "Cosmetics", "Capes, hats, wings, pets and emotes only Mikraze players see", Category.VISUAL, true);
	}

	@Override public String keywords() { return "cape wavy cloth dune collab hat wings pet emote aura trail badge wardrobe skin"; }
}
