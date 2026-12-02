package sh.rikka.client.game.event;

import sh.rikka.client.core.event.CancellableEvent;

public final class MouseScrollEvent extends CancellableEvent {
	private final double horizontal;
	private final double vertical;

	MouseScrollEvent(double horizontal, double vertical) {
		this.horizontal = horizontal;
		this.vertical = vertical;
	}

	public double horizontal() {
		return this.horizontal;
	}

	public double vertical() {
		return this.vertical;
	}
}
