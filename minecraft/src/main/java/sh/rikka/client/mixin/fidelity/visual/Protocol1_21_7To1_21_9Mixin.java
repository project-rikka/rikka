package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.protocols.v1_21_5to1_21_6.packet.ClientboundPackets1_21_6;
import com.viaversion.viaversion.protocols.v1_21_7to1_21_9.Protocol1_21_7To1_21_9;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.visual.GameTestMarkers;

@Mixin(value = Protocol1_21_7To1_21_9.class, remap = false)
abstract class Protocol1_21_7To1_21_9Mixin {
	@Inject(method = "registerPackets", at = @At("RETURN"))
	private void rikka$gameTestMarkers(CallbackInfo callback) {
		((Protocol1_21_7To1_21_9) (Object) this).registerClientbound(ClientboundPackets1_21_6.CUSTOM_PAYLOAD, GameTestMarkers.intercept());
	}
}
