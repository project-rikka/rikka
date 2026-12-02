package sh.rikka.client.mixin.protocol;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import java.net.InetSocketAddress;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.ServerStatusPinger;
import net.minecraft.network.Connection;
import net.minecraft.server.network.EventLoopGroupHolder;
import net.minecraft.util.debugchart.LocalSampleLogger;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ProtocolTranslator;
import sh.rikka.client.protocol.VersionResolver;

@Mixin(ServerStatusPinger.class)
abstract class ServerStatusPingerMixin {
	@WrapOperation(
		method = "pingServer",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/network/Connection;connectToServer(Ljava/net/InetSocketAddress;Lnet/minecraft/server/network/EventLoopGroupHolder;Lnet/minecraft/util/debugchart/LocalSampleLogger;)Lnet/minecraft/network/Connection;"
		)
	)
	private Connection rikka$connect(
		InetSocketAddress address,
		EventLoopGroupHolder eventLoopGroupHolder,
		@Nullable LocalSampleLogger bandwidthLogger,
		Operation<Connection> original,
		@Local(argsOnly = true) ServerData data
	) {
		return ProtocolTranslator.connecting(VersionResolver.forPing(data), () -> original.call(address, eventLoopGroupHolder, bandwidthLogger));
	}
}
