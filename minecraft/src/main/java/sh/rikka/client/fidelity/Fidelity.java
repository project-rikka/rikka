package sh.rikka.client.fidelity;

import sh.rikka.client.core.event.EventBus;
import sh.rikka.client.fidelity.visual.BlockStateCaches;

public final class Fidelity {
	private Fidelity() {
	}

	public static void subscribe(EventBus events) {
		events.subscribe(new BlockStateCaches());
	}
}
