package sh.rikka.client.mixin.protocol;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.nio.file.Path;
import java.util.Optional;
import net.minecraft.client.multiplayer.ClientCommonPacketListenerImpl;
import net.minecraft.network.Connection;
import net.minecraft.network.DisconnectionDetails;
import net.minecraft.network.protocol.Packet;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ProtocolTranslator;

@Mixin(ClientCommonPacketListenerImpl.class)
abstract class ClientCommonPacketListenerImplMixin {
	@Shadow
	@Final
	protected Connection connection;

	@WrapWithCondition(
		method = "onPacketError",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/network/Connection;disconnect(Lnet/minecraft/network/DisconnectionDetails;)V")
	)
	private boolean rikka$disconnectOnPacketError(Connection connection, DisconnectionDetails details) {
		return !this.rikka$toleratesPacketErrors();
	}

	@Inject(method = "storeDisconnectionReport", at = @At("HEAD"), cancellable = true)
	private void rikka$skipPacketErrorReport(@Nullable Packet<?> packet, Throwable cause, CallbackInfoReturnable<Optional<Path>> callback) {
		if (packet != null && this.rikka$toleratesPacketErrors()) {
			callback.setReturnValue(Optional.empty());
		}
	}

	@Unique
	private boolean rikka$toleratesPacketErrors() {
		return ProtocolTranslator.serverVersion(this.connection).olderThanOrEqualTo(ProtocolVersion.v1_20_3);
	}
}
