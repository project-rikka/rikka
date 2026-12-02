package sh.rikka.client.fidelity.world;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.SharedConstants;
import sh.rikka.client.protocol.ServerVersion;

public final class ChatLength {
	private static final int LEGACY_LIMIT = 100;

	private ChatLength() {
	}

	public static int limit() {
		return ServerVersion.atMost(ProtocolVersion.v1_10) ? LEGACY_LIMIT : SharedConstants.MAX_CHAT_LENGTH;
	}
}
