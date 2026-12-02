package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.net.InetSocketAddress;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.resolver.ServerAddress;
import net.minecraft.network.Connection;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.world.LegacyChatSessions;
import sh.rikka.client.protocol.ServerVersion;
import sh.rikka.client.protocol.TranslatedConnection;

@Mixin(targets = "net.minecraft.client.gui.screens.ConnectScreen$1")
abstract class ConnectScreenConnectorMixin {
	@Shadow
	@Final
	ServerAddress val$hostAndPort;

	@Shadow
	@Final
	Minecraft val$minecraft;

	@Inject(method = "run", at = @At(value = "INVOKE", target = "Lio/netty/channel/ChannelFuture;syncUninterruptibly()Lio/netty/channel/ChannelFuture;", shift = At.Shift.AFTER))
	private void rikka$setUpChatSessions(CallbackInfo callback, @Local Connection connection) {
		UserConnection user = ((TranslatedConnection) connection).rikka$user();
		if (user != null) {
			LegacyChatSessions.install(this.val$minecraft, user);
		}
	}

	@WrapOperation(method = "run", at = @At(value = "INVOKE", target = "Ljava/net/InetSocketAddress;getHostName()Ljava/lang/String;", ordinal = 0))
	private String rikka$handshakeHost(InetSocketAddress address, Operation<String> original) {
		if (ServerVersion.current() == ProtocolVersion.v1_17) {
			return this.val$hostAndPort.getHost();
		}
		return ServerVersion.atMost(ProtocolVersion.v1_16_4) ? address.getHostString() : original.call(address);
	}

	@WrapOperation(method = "run", at = @At(value = "INVOKE", target = "Ljava/net/InetSocketAddress;getPort()I", ordinal = 0))
	private int rikka$handshakePort(InetSocketAddress address, Operation<Integer> original) {
		return ServerVersion.current() == ProtocolVersion.v1_17 ? this.val$hostAndPort.getPort() : original.call(address);
	}
}
