package sh.rikka.client.protocol;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.net.InetSocketAddress;
import java.util.function.Consumer;
import net.minecraft.SharedConstants;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.chat.Component;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;

public final class VersionResolver {
	private static final Component DETECTING = Component.translatable("rikka.protocol.detecting");

	private VersionResolver() {
	}

	public static VersionChoice defaultChoice() {
		return VersionChoice.parse(RikkaClient.preferences().serverVersion().get());
	}

	public static void setDefaultChoice(VersionChoice choice) {
		RikkaClient.preferences().serverVersion().set(choice.serialize());
	}

	public static VersionChoice choiceFor(ServerData server) {
		VersionChoice pinned = ((ServerVersionPin) server).rikka$choice();
		return pinned != null ? pinned : defaultChoice();
	}

	public static ProtocolVersion forPing(ServerData server) {
		return choiceFor(server) instanceof VersionChoice.Fixed(ProtocolVersion version) ? version : ProtocolTranslator.NATIVE;
	}

	public static ProtocolVersion forConnection(ServerData server, InetSocketAddress address, Consumer<Component> status) {
		if (choiceFor(server) instanceof VersionChoice.Fixed(ProtocolVersion version)) {
			return version;
		}
		ProtocolVersion known = advertised(server);
		if (known != null) {
			return known;
		}
		status.accept(DETECTING);
		return ServerVersionProbe.probe(address).orElse(ProtocolTranslator.NATIVE);
	}

	private static @Nullable ProtocolVersion advertised(ServerData server) {
		ProtocolVersion advertised = ((ServerVersionPin) server).rikka$advertised();
		if (advertised != null) {
			return advertised;
		}
		if (server.state() != ServerData.State.SUCCESSFUL && server.state() != ServerData.State.INCOMPATIBLE) {
			return null;
		}
		return ServerVersionProbe.resolve(server.protocol, server.version.getString()).orElse(null);
	}

	public static void statusReceived(ServerData server, ProtocolVersion spoken) {
		int nativeProtocol = SharedConstants.getProtocolVersion();
		if (spoken != ProtocolTranslator.NATIVE) {
			if (server.protocol == spoken.getOriginalVersion()) {
				server.protocol = nativeProtocol;
			}
			return;
		}
		ProtocolVersion advertised = ServerVersionProbe.resolve(server.protocol, server.version.getString()).orElse(null);
		((ServerVersionPin) server).rikka$setAdvertised(advertised);
		if (advertised != null) {
			server.protocol = nativeProtocol;
		}
	}
}
