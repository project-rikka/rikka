package sh.rikka.client.mixin.fidelity.world;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.protocols.v1_18_2to1_19.provider.AckSequenceProvider;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(value = AckSequenceProvider.class, remap = false)
abstract class SequenceAckMixin {
	@Inject(method = "handleSequence", at = @At("HEAD"), cancellable = true)
	private void rikka$dropSequenceAcknowledgement(UserConnection connection, int sequence, CallbackInfo callback) {
		callback.cancel();
	}
}
