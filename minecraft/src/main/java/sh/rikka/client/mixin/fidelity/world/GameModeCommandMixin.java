package sh.rikka.client.mixin.fidelity.world;

import com.viaversion.viaversion.api.minecraft.GameMode;
import com.viaversion.viaversion.api.protocol.AbstractProtocol;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.protocols.v1_21_4to1_21_5.packet.ClientboundPacket1_21_5;
import com.viaversion.viaversion.protocols.v1_21_4to1_21_5.packet.ServerboundPacket1_21_5;
import com.viaversion.viaversion.protocols.v1_21_4to1_21_5.packet.ServerboundPackets1_21_5;
import com.viaversion.viaversion.protocols.v1_21_5to1_21_6.Protocol1_21_5To1_21_6;
import com.viaversion.viaversion.protocols.v1_21_5to1_21_6.packet.ClientboundPacket1_21_6;
import com.viaversion.viaversion.protocols.v1_21_5to1_21_6.packet.ServerboundPacket1_21_6;
import com.viaversion.viaversion.protocols.v1_21_5to1_21_6.packet.ServerboundPackets1_21_6;
import java.util.Locale;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.RikkaClient;

@Mixin(value = Protocol1_21_5To1_21_6.class, remap = false)
abstract class GameModeCommandMixin extends AbstractProtocol<ClientboundPacket1_21_5, ClientboundPacket1_21_6, ServerboundPacket1_21_5, ServerboundPacket1_21_6> {
	protected GameModeCommandMixin(
		Class<ClientboundPacket1_21_5> unmappedClientboundPacketType,
		Class<ClientboundPacket1_21_6> mappedClientboundPacketType,
		Class<ServerboundPacket1_21_5> mappedServerboundPacketType,
		Class<ServerboundPacket1_21_6> unmappedServerboundPacketType
	) {
		super(unmappedClientboundPacketType, mappedClientboundPacketType, mappedServerboundPacketType, unmappedServerboundPacketType);
	}

	@Inject(method = "registerPackets", at = @At("RETURN"))
	private void rikka$sendGameModeAsSignedCommand(CallbackInfo callback) {
		this.registerServerbound(ServerboundPackets1_21_6.CHANGE_GAME_MODE, ServerboundPackets1_21_5.CHAT_COMMAND, wrapper -> {
			if (wrapper.user().getProtocolInfo().serverProtocolVersion().olderThanOrEqualTo(ProtocolVersion.v1_20_3)) {
				RikkaClient.LOGGER.warn("dropped a game mode change, unsigned commands to servers before 1.20.5 are not allowed");
				wrapper.cancel();
				return;
			}
			GameMode mode = GameMode.getById(wrapper.read(Types.VAR_INT));
			wrapper.write(Types.STRING, "gamemode " + mode.name().toLowerCase(Locale.ROOT));
		}, true);
	}
}
