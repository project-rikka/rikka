package sh.rikka.client.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.SharedConstants;
import sh.rikka.client.protocol.ServerVersion;

public final class ChatLimit {
	private static final int LEGACY_MAX_LENGTH = 100;

	private ChatLimit() {
	}

	public static int maxLength() {
		return ServerVersion.atMost(ProtocolVersion.v1_9_3) ? LEGACY_MAX_LENGTH : SharedConstants.MAX_CHAT_LENGTH;
	}
}
