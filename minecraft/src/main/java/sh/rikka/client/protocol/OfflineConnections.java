package sh.rikka.client.protocol;

import com.viaversion.viaversion.api.Via;
import com.viaversion.viaversion.api.connection.ProtocolInfo;
import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.protocol.ProtocolPathEntry;
import com.viaversion.viaversion.api.protocol.ProtocolPipeline;
import com.viaversion.viaversion.api.protocol.packet.State;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.connection.UserConnectionImpl;
import com.viaversion.viaversion.protocol.ProtocolPipelineImpl;
import io.netty.channel.embedded.EmbeddedChannel;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

public final class OfflineConnections {
	private static final Map<ProtocolVersion, UserConnection> CONNECTIONS = new ConcurrentHashMap<>();

	private OfflineConnections() {
	}

	public static UserConnection forServer(ProtocolVersion server) {
		return CONNECTIONS.computeIfAbsent(server, OfflineConnections::create);
	}

	private static UserConnection create(ProtocolVersion server) {
		UserConnection user = new UserConnectionImpl(new EmbeddedChannel(), true);
		ProtocolPipeline pipeline = new ProtocolPipelineImpl(user);
		List<ProtocolPathEntry> path = Via.getManager().getProtocolManager().getProtocolPath(ProtocolTranslator.NATIVE, server);
		if (path == null) {
			throw new IllegalStateException("no protocol path from " + ProtocolTranslator.NATIVE.getName() + " to " + server.getName());
		}
		for (ProtocolPathEntry entry : path) {
			pipeline.add(entry.protocol());
			entry.protocol().init(user);
		}
		ProtocolInfo info = user.getProtocolInfo();
		info.setState(State.PLAY);
		info.setProtocolVersion(ProtocolTranslator.NATIVE);
		info.setServerProtocolVersion(server);
		return user;
	}
}
