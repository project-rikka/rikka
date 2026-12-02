package sh.rikka.client.mixin.fidelity.items;

import com.viaversion.viaversion.protocols.v1_21_2to1_21_4.packet.ServerboundPackets1_21_4;
import com.viaversion.viaversion.protocols.v1_21_4to1_21_5.packet.ServerboundPacket1_21_5;
import com.viaversion.viaversion.protocols.v1_21to1_21_2.packet.ClientboundPacket1_21_2;
import com.viaversion.viaversion.protocols.v1_21_4to1_21_5.Protocol1_21_4To1_21_5;
import com.viaversion.viaversion.protocols.v1_21_4to1_21_5.packet.ServerboundPackets1_21_5;
import com.viaversion.viaversion.protocols.v1_21_4to1_21_5.rewriter.BlockItemPacketRewriter1_21_5;
import com.viaversion.viaversion.rewriter.StructuredItemRewriter;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.RikkaClient;

@Mixin(value = BlockItemPacketRewriter1_21_5.class, remap = false)
abstract class BlockItemPacketRewriter1_21_5Mixin extends StructuredItemRewriter<ClientboundPacket1_21_2, ServerboundPacket1_21_5, Protocol1_21_4To1_21_5> {
	BlockItemPacketRewriter1_21_5Mixin(Protocol1_21_4To1_21_5 protocol) {
		super(protocol);
	}

	@Inject(method = "registerPackets", at = @At("RETURN"))
	private void rikka$refuseHashedClicks(CallbackInfo callback) {
		this.protocol.registerServerbound(ServerboundPackets1_21_5.CONTAINER_CLICK, ServerboundPackets1_21_4.CONTAINER_CLICK, wrapper -> {
			RikkaClient.LOGGER.warn("dropped a direct 1.21.5 container click; use MultiPlayerGameMode#handleContainerInput");
			wrapper.cancel();
		}, true);
	}
}
