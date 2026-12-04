package sh.rikka.client.mixin.chat;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import net.minecraft.client.gui.Hud;
import net.minecraft.client.gui.components.ChatComponent;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.mods.chat.ChatHooks;

@Mixin(Hud.class)
abstract class ChatHudMixin {
	@WrapOperation(
		method = "onDisconnected",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/ChatComponent;clearMessages(Z)V")
	)
	private void rikka$keepHistory(ChatComponent chat, boolean history, Operation<Void> original) {
		if (ChatHooks.keepsHistory()) {
			ChatHooks.disconnected();
		} else {
			original.call(chat, history);
		}
	}
}
