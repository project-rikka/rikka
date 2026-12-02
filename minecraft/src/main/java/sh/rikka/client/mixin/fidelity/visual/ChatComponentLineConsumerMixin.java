package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.multiplayer.chat.GuiMessageTag;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(targets = "net.minecraft.client.gui.components.ChatComponent$1")
abstract class ChatComponentLineConsumerMixin {
	@ModifyExpressionValue(
		method = "accept",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/chat/GuiMessage$Line;tag()Lnet/minecraft/client/multiplayer/chat/GuiMessageTag;")
	)
	private @Nullable GuiMessageTag rikka$withoutIndicator(@Nullable GuiMessageTag tag) {
		return ServerVersion.olderThan(ProtocolVersion.v1_19_1) ? null : tag;
	}
}
