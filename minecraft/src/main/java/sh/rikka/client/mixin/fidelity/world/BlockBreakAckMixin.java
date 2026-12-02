package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.minecraft.BlockPosition;
import com.viaversion.viaversion.api.protocol.packet.ClientboundPacketType;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.protocols.v1_17_1to1_18.packet.ClientboundPackets1_18;
import com.viaversion.viaversion.protocols.v1_18_2to1_19.Protocol1_18_2To1_19;
import com.viaversion.viaversion.protocols.v1_18_2to1_19.rewriter.WorldPacketRewriter1_19;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.world.BlockBreakAcknowledgements;

@Mixin(value = WorldPacketRewriter1_19.class, remap = false)
abstract class BlockBreakAckMixin {
	@WrapOperation(
		method = "register",
		at = @At(
			value = "INVOKE",
			target = "Lcom/viaversion/viaversion/protocols/v1_18_2to1_19/Protocol1_18_2To1_19;cancelClientbound(Lcom/viaversion/viaversion/api/protocol/packet/ClientboundPacketType;)V"
		)
	)
	private static void rikka$deliverBlockBreakAcknowledgements(Protocol1_18_2To1_19 protocol, ClientboundPacketType packet, Operation<Void> original) {
		protocol.registerClientbound(ClientboundPackets1_18.BLOCK_BREAK_ACK, null, wrapper -> {
			BlockPosition position = wrapper.read(Types.BLOCK_POSITION1_14);
			int stateId = wrapper.read(Types.VAR_INT);
			int action = wrapper.read(Types.VAR_INT);
			boolean accepted = wrapper.read(Types.BOOLEAN);
			wrapper.cancel();
			BlockBreakAcknowledgements.deliver(position, stateId, action, accepted);
		});
	}
}
