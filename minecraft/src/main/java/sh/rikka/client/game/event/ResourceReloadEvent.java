package sh.rikka.client.game.event;

import sh.rikka.client.core.event.Event;

public final class ResourceReloadEvent implements Event {
	static final ResourceReloadEvent INSTANCE = new ResourceReloadEvent();

	private ResourceReloadEvent() {
	}
}
