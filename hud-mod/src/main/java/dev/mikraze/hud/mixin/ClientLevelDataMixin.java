package dev.mikraze.hud.mixin;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import dev.mikraze.hud.module.Modules;
import dev.mikraze.hud.module.TimeChanger;
import net.minecraft.client.multiplayer.ClientLevel;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

@Mixin(ClientLevel.ClientLevelData.class)
public class ClientLevelDataMixin {
	/** Time Changer: your screen shows a fixed time; the server's time is untouched. */
	@ModifyReturnValue(method = "getDayTime", at = @At("RETURN"))
	private long mikraze$time(long real) {
		TimeChanger.setReal(real);
		var tc = Modules.TIME_CHANGER;
		return tc.enabled ? (real / 24000L) * 24000L + tc.fixed() : real;
	}
}
