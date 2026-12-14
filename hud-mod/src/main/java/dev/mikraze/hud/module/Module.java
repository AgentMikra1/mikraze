package dev.mikraze.hud.module;

import dev.mikraze.hud.setting.Setting;
import java.util.ArrayList;
import java.util.List;

/** Something you can switch on and off in the Right Shift menu. */
public abstract class Module {
	public final String id;
	public final String name;
	public final String description;
	public final Category category;
	public boolean enabled;
	public final List<Setting<?>> settings = new ArrayList<>();
	/** 0..1, animates the toggle switch in the menu. */
	public float anim;

	protected Module(String id, String name, String description, Category category, boolean enabledByDefault) {
		this.id = id;
		this.name = name;
		this.description = description;
		this.category = category;
		this.enabled = enabledByDefault;
		this.anim = enabledByDefault ? 1f : 0f;
	}

	protected <S extends Setting<?>> S add(S s) { settings.add(s); return s; }

	public void toggle() { enabled = !enabled; }

	/** Called every client tick (20 per second) while enabled. */
	public void tick() {}

	/** Called at the start of every client tick while enabled (before the game reads keys). */
	public void preTick() {}

	/** Words the menu search matches on, besides the name and description. */
	public String keywords() { return ""; }
}
