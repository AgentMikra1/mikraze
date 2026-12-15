package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;
import dev.mikraze.hud.setting.ChoiceSetting;
import java.util.List;

/** The Mikraze home screen that replaces the vanilla title screen. */
public class TitleMenu extends Module {
	public final ChoiceSetting background = add(new ChoiceSetting("background", "Background", "Mikraze",
		List.of("Mikraze", "Panorama", "Custom image")));
	public final BoolSetting parallax = add(new BoolSetting("parallax", "Move with mouse", true));
	public final BoolSetting embers = add(new BoolSetting("embers", "Embers", true));
	public final BoolSetting tips = add(new BoolSetting("tips", "Tips under the logo", true));
	public final BoolSetting recent = add(new BoolSetting("recent", "Jump back in", true));
	public final BoolSetting quick = add(new BoolSetting("quick", "Quick toggles", true));

	public TitleMenu() {
		super("titlemenu", "Mikraze Home Screen", "Mikraze's own main menu with quick join and toggles", Category.VISUAL, true);
	}

	@Override public String keywords() { return "title main menu home screen background wallpaper"; }
}
