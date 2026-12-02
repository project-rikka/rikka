package sh.rikka.client.protocol;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import org.jspecify.annotations.Nullable;

public interface ServerVersionPin {
	@Nullable VersionChoice rikka$choice();

	void rikka$setChoice(@Nullable VersionChoice choice);

	@Nullable ProtocolVersion rikka$advertised();

	void rikka$setAdvertised(@Nullable ProtocolVersion version);
}
