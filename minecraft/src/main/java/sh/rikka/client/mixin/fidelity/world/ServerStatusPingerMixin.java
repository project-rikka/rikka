package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.net.InetSocketAddress;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.ServerStatusPinger;
import net.minecraft.client.multiplayer.resolver.ServerAddress;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.VersionResolver;

@Mixin(ServerStatusPinger.class)
abstract class ServerStatusPingerMixin {
	@WrapOperation(
		method = "pingServer",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/resolver/ServerAddress;getHost()Ljava/lang/String;")
	)
	private String rikka$redirectedHost(
		ServerAddress address, Operation<String> original, @Local InetSocketAddress resolved, @Local(argsOnly = true) ServerData data
	) {
		return VersionResolver.forPing(data).olderThanOrEqualTo(ProtocolVersion.v1_16_4) ? resolved.getHostString() : original.call(address);
	}

	@WrapOperation(
		method = "pingServer",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/resolver/ServerAddress;getPort()I")
	)
	private int rikka$redirectedPort(
		ServerAddress address, Operation<Integer> original, @Local InetSocketAddress resolved, @Local(argsOnly = true) ServerData data
	) {
		return VersionResolver.forPing(data).olderThanOrEqualTo(ProtocolVersion.v1_16_4) ? resolved.getPort() : original.call(address);
	}
}
