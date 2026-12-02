package sh.rikka.client.fidelity.items;

import com.viaversion.viaversion.api.connection.UserConnection;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import sh.rikka.client.protocol.TranslatedConnection;

public final class ServerConnection {
	private ServerConnection() {
	}

	public static UserConnection user() {
		ClientPacketListener listener = Minecraft.getInstance().getConnection();
		if (listener == null) {
			throw new IllegalStateException("not connected");
		}
		UserConnection user = ((TranslatedConnection) listener.getConnection()).rikka$user();
		if (user == null) {
			throw new IllegalStateException("connection is not translated");
		}
		return user;
	}
}
