package sh.rikka.client.fidelity.world;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.minecraft.BlockPosition;
import com.viaversion.viaversion.api.protocol.packet.Direction;
import com.viaversion.viaversion.api.protocol.packet.PacketWrapper;
import com.viaversion.viaversion.api.protocol.packet.State;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.protocols.v1_17_1to1_18.packet.ClientboundPackets1_18;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.OfflineConnections;

public final class LegacyBlockStates {
	private static final int LEVEL_EVENT_BLOCK_BREAK = 2001;

	private LegacyBlockStates() {
	}

	public static @Nullable BlockState fromServer1_18_2(int stateId) {
		UserConnection user = OfflineConnections.forServer(ProtocolVersion.v1_18_2);
		synchronized (user) {
			return translate(user, stateId);
		}
	}

	private static @Nullable BlockState translate(UserConnection user, int stateId) {
		try {
			PacketWrapper event = PacketWrapper.create(ClientboundPackets1_18.LEVEL_EVENT, user);
			event.write(Types.INT, LEVEL_EVENT_BLOCK_BREAK);
			event.write(Types.BLOCK_POSITION1_14, new BlockPosition(0, 0, 0));
			event.write(Types.INT, stateId);
			event.write(Types.BOOLEAN, false);
			event.resetReader();
			user.getProtocolInfo().getPipeline().transform(Direction.CLIENTBOUND, State.PLAY, event);
			event.read(Types.INT);
			event.read(Types.BLOCK_POSITION1_14);
			return Block.stateById(event.read(Types.INT));
		} catch (Exception failure) {
			RikkaClient.LOGGER.error("failed to translate 1.18.2 block state {}", stateId, failure);
			return null;
		}
	}
}
