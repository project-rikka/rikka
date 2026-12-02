package sh.rikka.client.protocol;

import com.viaversion.viaversion.api.connection.UserConnection;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import org.jspecify.annotations.Nullable;

public final class ServerConnection {
	private ServerConnection() {
	}

	public static @Nullable UserConnection user() {
		ClientPacketListener listener = Minecraft.getInstance().getConnection();
		return listener == null ? null : ((TranslatedConnection) listener.getConnection()).rikka$user();
	}

	public static UserConnection requireUser() {
		UserConnection user = user();
		if (user == null) {
			throw new IllegalStateException("not connected through a translated connection");
		}
		return user;
	}
}
