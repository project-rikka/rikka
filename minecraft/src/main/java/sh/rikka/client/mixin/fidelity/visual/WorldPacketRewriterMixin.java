package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.packet.ClientboundPacketType;
import com.viaversion.viaversion.api.protocol.remapper.PacketHandler;
import com.viaversion.viaversion.protocols.v1_12_2to1_13.Protocol1_12_2To1_13;
import com.viaversion.viaversion.protocols.v1_12_2to1_13.rewriter.WorldPacketRewriter1_13;
import com.viaversion.viaversion.protocols.v1_12to1_12_1.packet.ClientboundPackets1_12_1;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.visual.FootstepParticle;

@Mixin(WorldPacketRewriter1_13.class)
abstract class WorldPacketRewriterMixin {
	@WrapOperation(
		method = "register",
		at = @At(
			value = "INVOKE",
			target = "Lcom/viaversion/viaversion/protocols/v1_12_2to1_13/Protocol1_12_2To1_13;registerClientbound(Lcom/viaversion/viaversion/api/protocol/packet/ClientboundPacketType;Lcom/viaversion/viaversion/api/protocol/remapper/PacketHandler;)V"
		)
	)
	private static void rikka$footsteps(
		Protocol1_12_2To1_13 protocol, ClientboundPacketType type, PacketHandler handler, Operation<Void> original
	) {
		original.call(protocol, type, type == ClientboundPackets1_12_1.LEVEL_PARTICLES ? FootstepParticle.intercept(handler) : handler);
	}
}
