package sh.rikka.client.mixin.protocol;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import io.netty.channel.ChannelFuture;
import java.net.InetSocketAddress;
import java.util.Optional;
import net.minecraft.client.gui.screens.ConnectScreen;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.Connection;
import net.minecraft.server.network.EventLoopGroupHolder;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ProtocolTranslator;
import sh.rikka.client.protocol.VersionResolver;

@Mixin(targets = "net.minecraft.client.gui.screens.ConnectScreen$1")
abstract class ConnectScreenConnectorMixin {
	@Shadow
	@Final
	ServerData val$server;

	@Shadow
	@Final
	ConnectScreen this$0;

	@Unique
	private ProtocolVersion rikka$version = ProtocolTranslator.NATIVE;

	@WrapOperation(method = "run", at = @At(value = "INVOKE", target = "Ljava/util/Optional;get()Ljava/lang/Object;"))
	private Object rikka$resolveVersion(Optional<?> resolved, Operation<Object> original) {
		InetSocketAddress address = (InetSocketAddress) original.call(resolved);
		ConnectScreenInvoker screen = (ConnectScreenInvoker) this.this$0;
		this.rikka$version = VersionResolver.forConnection(this.val$server, address, screen::rikka$updateStatus);
		return address;
	}

	@WrapOperation(
		method = "run",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/network/Connection;connect(Ljava/net/InetSocketAddress;Lnet/minecraft/server/network/EventLoopGroupHolder;Lnet/minecraft/network/Connection;)Lio/netty/channel/ChannelFuture;"
		)
	)
	private ChannelFuture rikka$connect(InetSocketAddress address, EventLoopGroupHolder group, Connection connection, Operation<ChannelFuture> original) {
		ProtocolVersion version = this.rikka$version;
		ChannelFuture future = ProtocolTranslator.connecting(version, () -> original.call(address, group, connection));
		ProtocolTranslator.entered(future.channel(), version);
		return future;
	}
}
