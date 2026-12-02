package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.ClientBrandRetriever;
import net.minecraft.client.multiplayer.ClientHandshakePacketListenerImpl;
import net.minecraft.network.Connection;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ClientHandshakePacketListenerImpl.class)
abstract class ClientHandshakePacketListenerImplMixin {
	@WrapOperation(method = "handleCompression", at = @At(value = "INVOKE", target = "Lnet/minecraft/network/Connection;setupCompression(IZ)V"))
	private void rikka$validateDecompressedSizes(Connection connection, int threshold, boolean validateDecompressed, Operation<Void> original) {
		original.call(connection, threshold, validateDecompressed || ServerVersion.atMost(ProtocolVersion.v1_17));
	}

	@WrapOperation(
		method = "handleLoginFinished",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/ClientBrandRetriever;getClientModName()Ljava/lang/String;")
	)
	private String rikka$presentAsVanilla(Operation<String> original) {
		return ServerVersion.isTranslated() ? ClientBrandRetriever.VANILLA_NAME : original.call();
	}
}
