package sh.rikka.client.fidelity.world;

import com.viaversion.viaversion.libs.gson.JsonElement;
import com.viaversion.nbt.tag.Tag;
import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.protocol.packet.Direction;
import com.viaversion.viaversion.api.protocol.packet.PacketWrapper;
import com.viaversion.viaversion.api.protocol.packet.State;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.api.type.Types;
import com.viaversion.viaversion.protocols.v1_13_2to1_14.packet.ClientboundPackets1_14;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;

public final class ComponentTranslator {
	private static final int WINDOW_ID = 1;
	private static final int WINDOW_TYPE = 0;

	private static @Nullable UserConnection user;

	private ComponentTranslator() {
	}

	public static synchronized @Nullable Tag fromServer1_14(JsonElement component) {
		try {
			if (user == null) {
				user = OfflineUser.create(ProtocolVersion.v1_14);
			}
			PacketWrapper screen = PacketWrapper.create(ClientboundPackets1_14.OPEN_SCREEN, user);
			screen.write(Types.VAR_INT, WINDOW_ID);
			screen.write(Types.VAR_INT, WINDOW_TYPE);
			screen.write(Types.COMPONENT, component);
			screen.resetReader();
			user.getProtocolInfo().getPipeline().transform(Direction.CLIENTBOUND, State.PLAY, screen);
			screen.read(Types.VAR_INT);
			screen.read(Types.VAR_INT);
			return screen.read(Types.TAG);
		} catch (Exception failure) {
			RikkaClient.LOGGER.error("failed to translate a 1.14 text component", failure);
			return null;
		}
	}
}
