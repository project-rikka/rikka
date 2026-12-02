package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.network.Connection;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.TranslatedConnection;

@Mixin(targets = "net.minecraft.client.multiplayer.ServerStatusPinger$1")
abstract class ServerStatusPingerListenerMixin {
	@Shadow
	@Final
	Connection val$connection;

	@WrapOperation(
		method = "handleStatusResponse",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/multiplayer/ServerStatusPinger$1;sanitizeDescription(Lnet/minecraft/network/chat/Component;)Lnet/minecraft/network/chat/Component;"
		)
	)
	private Component rikka$keepRawDescription(Component description, Operation<Component> original) {
		return ((TranslatedConnection) this.val$connection).rikka$serverVersion().olderThanOrEqualTo(ProtocolVersion.v1_21_11) ? description : original.call(description);
	}
}
