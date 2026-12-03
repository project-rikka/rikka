package sh.rikka.client.mixin.preview;

import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.protocol.game.ClientboundContainerSetContentPacket;
import net.minecraft.network.protocol.game.ClientboundOpenScreenPacket;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.mods.preview.PreviewHooks;

@Mixin(ClientPacketListener.class)
abstract class ClientPacketListenerMixin {
	@Inject(method = "handleOpenScreen", at = @At("TAIL"))
	private void rikka$containerOpened(ClientboundOpenScreenPacket packet, CallbackInfo callback) {
		PreviewHooks.opened(packet.getContainerId(), packet.getTitle());
	}

	@Inject(method = "handleContainerContent", at = @At("TAIL"))
	private void rikka$containerContents(ClientboundContainerSetContentPacket packet, CallbackInfo callback) {
		PreviewHooks.contentsArrived(packet.containerId());
	}
}
