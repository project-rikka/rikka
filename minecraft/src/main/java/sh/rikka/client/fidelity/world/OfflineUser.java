package sh.rikka.client.fidelity.world;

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
import sh.rikka.client.protocol.ProtocolTranslator;

final class OfflineUser {
	private OfflineUser() {
	}

	static UserConnection create(ProtocolVersion server) {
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
