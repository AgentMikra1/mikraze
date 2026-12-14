package dev.mikraze.hud.mixin;

import dev.mikraze.hud.module.Modules;
import java.time.LocalTime;
import java.time.format.DateTimeFormatter;
import net.minecraft.ChatFormatting;
import net.minecraft.client.GuiMessageTag;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MessageSignature;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyVariable;

@Mixin(ChatComponent.class)
public class ChatComponentMixin {
	/** Chat Timestamps: "[14:05] message". */
	@ModifyVariable(method = "addMessage(Lnet/minecraft/network/chat/Component;Lnet/minecraft/network/chat/MessageSignature;Lnet/minecraft/client/GuiMessageTag;)V",
		at = @At("HEAD"), argsOnly = true, ordinal = 0)
	private Component mikraze$timestamp(Component msg) {
		var ct = Modules.CHAT_TIME;
		if (!ct.enabled) return msg;
		String pattern = switch (ct.format.get()) {
			case "12h" -> "h:mm a";
			case "24h + seconds" -> "HH:mm:ss";
			default -> "HH:mm";
		};
		String t = LocalTime.now().format(DateTimeFormatter.ofPattern(pattern));
		return Component.empty().append(Component.literal("[" + t + "] ").withStyle(ChatFormatting.DARK_GRAY)).append(msg);
	}
}
