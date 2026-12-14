package dev.mikraze.hud.setting;

import com.google.gson.JsonElement;
import com.google.gson.JsonPrimitive;
import java.util.List;

public class ChoiceSetting extends Setting<String> {
	public final List<String> options;

	public ChoiceSetting(String id, String name, String def, List<String> options) {
		super(id, name, def);
		this.options = options;
	}

	public void cycle(int dir) {
		int i = options.indexOf(value);
		value = options.get(Math.floorMod(i + dir, options.size()));
	}

	@Override public String display() { return value; }
	@Override public JsonElement save() { return new JsonPrimitive(value); }
	@Override public void load(JsonElement e) {
		if (e != null && e.isJsonPrimitive() && options.contains(e.getAsString())) value = e.getAsString();
	}
}
