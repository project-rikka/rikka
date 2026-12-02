package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.packet.PacketWrapper;
import com.viaversion.viaversion.protocols.v1_21to1_21_2.rewriter.EntityPacketRewriter1_21_2;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

@Mixin(value = EntityPacketRewriter1_21_2.class, remap = false)
abstract class IdlePacketMixin {
	@WrapOperation(
		method = "lambda$registerPackets$14",
		at = @At(value = "INVOKE", target = "Lcom/viaversion/viaversion/api/protocol/packet/PacketWrapper;cancel()V")
	)
	private void rikka$sendIdlePackets(PacketWrapper wrapper, Operation<Void> original) {
	}
}
