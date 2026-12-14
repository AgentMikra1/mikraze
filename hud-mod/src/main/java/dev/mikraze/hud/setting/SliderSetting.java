package dev.mikraze.hud.setting;

import com.google.gson.JsonElement;
import com.google.gson.JsonPrimitive;

public class SliderSetting extends Setting<Double> {
	public final double min, max, step;
	public final String suffix;

	public SliderSetting(String id, String name, double def, double min, double max, double step, String suffix) {
		super(id, name, def);
		this.min = min; this.max = max; this.step = step; this.suffix = suffix;
	}

	public double fraction() { return (value - min) / (max - min); }

	public void setFraction(double f) {
		double raw = min + Math.max(0, Math.min(1, f)) * (max - min);
		value = Math.round(raw / step) * step;
	}

	@Override public String display() {
		return (step >= 1 ? String.valueOf(Math.round(value)) : String.format("%.1f", value)) + suffix;
	}
	@Override public JsonElement save() { return new JsonPrimitive(value); }
	@Override public void load(JsonElement e) {
		if (e != null && e.isJsonPrimitive()) value = Math.max(min, Math.min(max, e.getAsDouble()));
	}
}
