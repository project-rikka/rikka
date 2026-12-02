package sh.rikka.client.protocol;

import net.minecraft.network.Connection;

public final class PhaseSwitch {
	private PhaseSwitch() {
	}

	public static void begin(Connection connection) {
		setAutoRead(connection, false);
	}

	public static void end(Connection connection) {
		setAutoRead(connection, true);
	}

	private static void setAutoRead(Connection connection, boolean autoRead) {
		if (ProtocolTranslator.switchesPhasesOnMainThread(ProtocolTranslator.serverVersion(connection))) {
			((TranslatedConnection) connection).rikka$setAutoRead(autoRead);
		}
	}
}
