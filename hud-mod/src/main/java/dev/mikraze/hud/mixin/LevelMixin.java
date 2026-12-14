package dev.mikraze.hud.mixin;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import dev.mikraze.hud.module.Modules;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

@Mixin(Level.class)
public class LevelMixin {
	/** Clear Weather: no rain or thunder on your screen. */
	@ModifyReturnValue(method = "getRainLevel", at = @At("RETURN"))
	private float mikraze$rain(float v) {
		return Modules.CLEAR_WEATHER.enabled && (Object) this instanceof ClientLevel ? 0f : v;
	}

	@ModifyReturnValue(method = "getThunderLevel", at = @At("RETURN"))
	private float mikraze$thunder(float v) {
		return Modules.CLEAR_WEATHER.enabled && (Object) this instanceof ClientLevel ? 0f : v;
	}
}
