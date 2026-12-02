package sh.rikka.client.game.event;

import sh.rikka.client.core.event.Event;

public final class DisconnectEvent implements Event {
	static final DisconnectEvent INSTANCE = new DisconnectEvent();

	private DisconnectEvent() {
	}
}
