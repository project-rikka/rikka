package sh.rikka.client.protocol;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import io.netty.util.AttributeKey;
import net.minecraft.network.Connection;

public final class ConnectionAttributes {
	public static final AttributeKey<ProtocolVersion> SERVER_VERSION = AttributeKey.newInstance("rikka-server-version");
	public static final AttributeKey<Connection> CONNECTION = AttributeKey.newInstance("rikka-connection");

	private ConnectionAttributes() {
	}
}
