package sh.rikka.client.mixin.protocol;

import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientCommonPacketListenerImpl;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.CommonListenerCookie;
import net.minecraft.network.Connection;
import net.minecraft.network.protocol.game.ClientboundStartConfigurationPacket;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.PhaseSwitch;

@Mixin(ClientPacketListener.class)
abstract class ClientPacketListenerMixin extends ClientCommonPacketListenerImpl {
	private ClientPacketListenerMixin(Minecraft minecraft, Connection connection, CommonListenerCookie cookie) {
		super(minecraft, connection, cookie);
	}

	@Inject(method = "handleConfigurationStart", at = @At("HEAD"))
	private void rikka$pauseReading(ClientboundStartConfigurationPacket packet, CallbackInfo callback) {
		PhaseSwitch.begin(this.connection);
	}

	@Inject(method = "handleConfigurationStart", at = @At("RETURN"))
	private void rikka$resumeReading(ClientboundStartConfigurationPacket packet, CallbackInfo callback) {
		PhaseSwitch.end(this.connection);
	}
}
