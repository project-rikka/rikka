package sh.rikka.client.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.game.ServerboundChangeGameModePacket;
import sh.rikka.client.protocol.ServerVersion;

public final class GameModeCommands {
	private static final String COMMAND = "gamemode ";

	private GameModeCommands() {
	}

	public static boolean sendAsCommand(ClientPacketListener listener, Packet<?> packet) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_5) && packet instanceof ServerboundChangeGameModePacket(var mode)) {
			listener.sendCommand(COMMAND + mode.getName());
			return true;
		}

		return false;
	}
}
