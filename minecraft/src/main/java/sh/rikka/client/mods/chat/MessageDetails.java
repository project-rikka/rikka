package sh.rikka.client.mods.chat;

import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import org.jspecify.annotations.Nullable;

final class MessageDetails {
	private final Component source;
	private final long epochMillis;
	private final int count;
	private final @Nullable PlayerInfo sender;
	private final boolean mentioned;
	private ChatLayout.@Nullable Slots slots;
	private int slotsVersion = -1;

	MessageDetails(Component source, long epochMillis, int count, @Nullable PlayerInfo sender, boolean mentioned) {
		this.source = source;
		this.epochMillis = epochMillis;
		this.count = count;
		this.sender = sender;
		this.mentioned = mentioned;
	}

	Component source() {
		return this.source;
	}

	long epochMillis() {
		return this.epochMillis;
	}

	int count() {
		return this.count;
	}

	@Nullable PlayerInfo sender() {
		return this.sender;
	}

	boolean mentioned() {
		return this.mentioned;
	}

	ChatLayout.@Nullable Slots slots(int version) {
		return this.slotsVersion == version ? this.slots : null;
	}

	void cache(ChatLayout.Slots slots, int version) {
		this.slots = slots;
		this.slotsVersion = version;
	}
}
