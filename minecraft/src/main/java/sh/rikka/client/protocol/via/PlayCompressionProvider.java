package sh.rikka.client.protocol.via;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.protocols.v1_8to1_9.provider.CompressionProvider;
import sh.rikka.client.protocol.ConnectionAttributes;

final class PlayCompressionProvider extends CompressionProvider {
	@Override
	public void handlePlayCompression(UserConnection user, int threshold) {
		user.getChannel().attr(ConnectionAttributes.CONNECTION).get().setupCompression(threshold, true);
	}
}
