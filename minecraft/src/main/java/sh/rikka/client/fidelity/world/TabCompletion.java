package sh.rikka.client.fidelity.world;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ServerVersion;

public final class TabCompletion {
	private static @Nullable Runnable held;

	private TabCompletion() {
	}

	public static boolean onlyOnTab() {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2);
	}

	public static void hold(Runnable request) {
		held = request;
	}

	public static void release() {
		Runnable request = held;
		held = null;
		if (request != null) {
			request.run();
		}
	}

	public static void discard() {
		held = null;
	}
}
