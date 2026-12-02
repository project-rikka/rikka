package sh.rikka.client.protocol;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import org.jspecify.annotations.Nullable;

public interface TranslatedConnection {
	ProtocolVersion rikka$serverVersion();

	void rikka$setServerVersion(ProtocolVersion version);

	@Nullable UserConnection rikka$user();

	void rikka$setUser(UserConnection user);

	void rikka$setAutoRead(boolean autoRead);
}
