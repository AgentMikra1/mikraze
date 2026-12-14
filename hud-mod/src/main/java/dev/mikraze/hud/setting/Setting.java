package dev.mikraze.hud.setting;

import com.google.gson.JsonElement;

/** One option shown under a module in the menu. */
public abstract class Setting<T> {
	public final String id;
	public final String name;
	protected T value;
	protected final T defaultValue;

	protected Setting(String id, String name, T def) {
		this.id = id;
		this.name = name;
		this.value = def;
		this.defaultValue = def;
	}

	public T get() { return value; }
	public void set(T v) { value = v; }
	public void reset() { value = defaultValue; }
	public abstract String display();
	public abstract JsonElement save();
	public abstract void load(JsonElement e);
}
