package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.BoolSetting;

/** Mikraze Friends in game: notifications and privacy. The friends list itself is on O. */
public class FriendsModule extends Module {
	public final BoolSetting messageToasts = add(new BoolSetting("msgtoasts", "Pop-ups for messages", true));
	public final BoolSetting onlineToasts = add(new BoolSetting("onlinetoasts", "Pop-ups when friends come online", true));
	public final BoolSetting shareServer = add(new BoolSetting("share", "Show friends which server I'm on", true));

	public FriendsModule() {
		super("friends", "Friends", "Chat with friends, see where they play, join them (press O)", Category.GAMEPLAY, true);
	}

	@Override public String keywords() { return "friends chat message social invite join party"; }
}
