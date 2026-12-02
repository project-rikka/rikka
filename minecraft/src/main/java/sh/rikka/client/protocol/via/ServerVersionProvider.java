package sh.rikka.client.protocol.via;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.protocol.version.BaseVersionProvider;
import sh.rikka.client.protocol.ConnectionAttributes;

final class ServerVersionProvider extends BaseVersionProvider {
	@Override
	public ProtocolVersion getClosestServerProtocol(UserConnection connection) throws Exception {
		if (!connection.isClientSide()) {
			return super.getClosestServerProtocol(connection);
		}
		return connection.getChannel().attr(ConnectionAttributes.SERVER_VERSION).get();
	}
}
