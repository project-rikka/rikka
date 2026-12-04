package sh.rikka.client.mods.chat;

import com.google.common.collect.MapMaker;
import java.util.concurrent.ConcurrentMap;
import net.minecraft.client.multiplayer.chat.GuiMessage;
import org.jspecify.annotations.Nullable;

final class MessageLog {
	private final ConcurrentMap<GuiMessage, MessageDetails> details = new MapMaker().weakKeys().makeMap();

	@Nullable MessageDetails of(GuiMessage message) {
		return this.details.get(message);
	}

	void put(GuiMessage message, MessageDetails details) {
		this.details.put(message, details);
	}

	void forget(GuiMessage message) {
		this.details.remove(message);
	}

	void replace(GuiMessage original, GuiMessage replacement) {
		MessageDetails carried = this.details.remove(original);
		if (carried != null) {
			this.details.put(replacement, carried);
		}
	}
}
