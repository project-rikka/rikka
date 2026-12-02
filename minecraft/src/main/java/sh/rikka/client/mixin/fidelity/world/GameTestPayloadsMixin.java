package sh.rikka.client.mixin.fidelity.world;

import com.viaversion.viaversion.api.protocol.AbstractProtocol;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.protocols.v1_21_5to1_21_6.packet.ClientboundPacket1_21_6;
import com.viaversion.viaversion.protocols.v1_21_5to1_21_6.packet.ClientboundPackets1_21_6;
import com.viaversion.viaversion.protocols.v1_21_5to1_21_6.packet.ServerboundPacket1_21_6;
import com.viaversion.viaversion.protocols.v1_21_7to1_21_9.Protocol1_21_7To1_21_9;
import com.viaversion.viaversion.protocols.v1_21_7to1_21_9.packet.ClientboundPacket1_21_9;
import com.viaversion.viaversion.protocols.v1_21_7to1_21_9.packet.ServerboundPacket1_21_9;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.world.GameTestMarkers;

@Mixin(value = Protocol1_21_7To1_21_9.class, remap = false)
abstract class GameTestPayloadsMixin extends AbstractProtocol<ClientboundPacket1_21_6, ClientboundPacket1_21_9, ServerboundPacket1_21_6, ServerboundPacket1_21_9> {
	protected GameTestPayloadsMixin(
		Class<ClientboundPacket1_21_6> unmappedClientboundPacketType,
		Class<ClientboundPacket1_21_9> mappedClientboundPacketType,
		Class<ServerboundPacket1_21_6> mappedServerboundPacketType,
		Class<ServerboundPacket1_21_9> unmappedServerboundPacketType
	) {
		super(unmappedClientboundPacketType, mappedClientboundPacketType, mappedServerboundPacketType, unmappedServerboundPacketType);
	}

	@Inject(method = "registerPackets", at = @At("RETURN"))
	private void rikka$showGameTestMarkers(CallbackInfo callback) {
		this.registerClientbound(ClientboundPackets1_21_6.CUSTOM_PAYLOAD, wrapper -> {
			String channel = wrapper.passthrough(Types.STRING);
			if (channel.equals(GameTestMarkers.ADD_MARKER)) {
				GameTestMarkers.add(wrapper.read(Types.REMAINING_BYTES));
				wrapper.cancel();
			} else if (channel.equals(GameTestMarkers.CLEAR)) {
				GameTestMarkers.clear();
				wrapper.cancel();
			}
		});
	}
}
