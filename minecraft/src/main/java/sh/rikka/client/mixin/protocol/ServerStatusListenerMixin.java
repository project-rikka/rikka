package sh.rikka.client.mixin.protocol;

import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.Connection;
import net.minecraft.network.protocol.status.ClientboundStatusResponsePacket;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.TranslatedConnection;
import sh.rikka.client.protocol.VersionResolver;

@Mixin(targets = "net.minecraft.client.multiplayer.ServerStatusPinger$1")
abstract class ServerStatusListenerMixin {
	@Shadow
	@Final
	ServerData val$data;

	@Shadow
	@Final
	Connection val$connection;

	@Inject(method = "handleStatusResponse", at = @At("RETURN"))
	private void rikka$recordVersion(ClientboundStatusResponsePacket packet, CallbackInfo callback) {
		VersionResolver.statusReceived(this.val$data, ((TranslatedConnection) this.val$connection).rikka$serverVersion());
	}
}
