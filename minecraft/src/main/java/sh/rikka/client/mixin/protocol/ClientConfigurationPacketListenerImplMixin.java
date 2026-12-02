package sh.rikka.client.mixin.protocol;

import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientCommonPacketListenerImpl;
import net.minecraft.client.multiplayer.ClientConfigurationPacketListenerImpl;
import net.minecraft.client.multiplayer.CommonListenerCookie;
import net.minecraft.network.Connection;
import net.minecraft.network.protocol.configuration.ClientboundFinishConfigurationPacket;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.PhaseSwitch;

@Mixin(ClientConfigurationPacketListenerImpl.class)
abstract class ClientConfigurationPacketListenerImplMixin extends ClientCommonPacketListenerImpl {
	private ClientConfigurationPacketListenerImplMixin(Minecraft minecraft, Connection connection, CommonListenerCookie cookie) {
		super(minecraft, connection, cookie);
	}

	@Inject(method = "handleConfigurationFinished", at = @At("HEAD"))
	private void rikka$pauseReading(ClientboundFinishConfigurationPacket packet, CallbackInfo callback) {
		PhaseSwitch.begin(this.connection);
	}

	@Inject(method = "handleConfigurationFinished", at = @At("RETURN"))
	private void rikka$resumeReading(ClientboundFinishConfigurationPacket packet, CallbackInfo callback) {
		PhaseSwitch.end(this.connection);
	}
}
