package sh.rikka.client.mixin.fidelity.world;

import com.viaversion.viaversion.api.protocol.AbstractProtocol;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.protocols.v1_10to1_11.Protocol1_10To1_11;
import com.viaversion.viaversion.protocols.v1_9_1to1_9_3.packet.ClientboundPackets1_9_3;
import com.viaversion.viaversion.protocols.v1_9_1to1_9_3.packet.ServerboundPackets1_9_3;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.world.ClientLocale;

@Mixin(value = Protocol1_10To1_11.class, remap = false)
abstract class ClientLocaleMixin extends AbstractProtocol<ClientboundPackets1_9_3, ClientboundPackets1_9_3, ServerboundPackets1_9_3, ServerboundPackets1_9_3> {
	protected ClientLocaleMixin(
		Class<ClientboundPackets1_9_3> unmappedClientboundPacketType,
		Class<ClientboundPackets1_9_3> mappedClientboundPacketType,
		Class<ServerboundPackets1_9_3> mappedServerboundPacketType,
		Class<ServerboundPackets1_9_3> unmappedServerboundPacketType
	) {
		super(unmappedClientboundPacketType, mappedClientboundPacketType, mappedServerboundPacketType, unmappedServerboundPacketType);
	}

	@Inject(method = "registerPackets", at = @At("RETURN"))
	private void rikka$uppercaseLocaleRegion(CallbackInfo callback) {
		this.appendServerbound(ServerboundPackets1_9_3.CLIENT_INFORMATION, wrapper -> {
			String locale = wrapper.passthrough(Types.STRING);
			wrapper.set(Types.STRING, 0, ClientLocale.uppercaseRegion(locale));
		});
	}
}
