package sh.rikka.client.mixin.chat;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import net.minecraft.client.gui.Gui;
import net.minecraft.client.gui.screens.ChatScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.player.LocalPlayer;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.mods.chat.ChatHooks;

@Mixin(LocalPlayer.class)
abstract class ChatLocalPlayerMixin {
	@WrapOperation(
		method = "clientSideCloseContainer",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Gui;setScreen(Lnet/minecraft/client/gui/screens/Screen;)V")
	)
	private void rikka$keepChatOpen(Gui gui, @Nullable Screen screen, Operation<Void> original) {
		if (screen == null && gui.screen() instanceof ChatScreen && ChatHooks.keepsChatOpen()) {
			return;
		}
		original.call(gui, screen);
	}
}
