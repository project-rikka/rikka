package sh.rikka.client.mixin.protocol;

import io.netty.channel.Channel;
import net.minecraft.network.Connection;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.ProtocolTranslator;

@Mixin(targets = "net.minecraft.network.Connection$1")
abstract class ConnectionInitializerMixin {
	@Shadow
	@Final
	Connection val$connection;

	@Inject(method = "initChannel", at = @At("RETURN"))
	private void rikka$translate(Channel channel, CallbackInfo callback) {
		ProtocolTranslator.inject(channel, this.val$connection);
	}
}
