package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.player.LocalPlayer;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Screen.class)
abstract class ScreenMixin {
	private static final String COMMAND_PREFIX = "/";

	@Inject(method = "clickCommandAction", at = @At("HEAD"), cancellable = true)
	private static void rikka$clickedChatText(LocalPlayer player, String command, @Nullable Screen screenAfterCommand, CallbackInfo callback) {
		if (ServerVersion.newerThan(ProtocolVersion.v1_21_4) || command.startsWith(COMMAND_PREFIX)) {
			return;
		}

		callback.cancel();
		if (ServerVersion.atMost(ProtocolVersion.v1_19)) {
			player.connection.sendChat(command);
		}
	}
}
