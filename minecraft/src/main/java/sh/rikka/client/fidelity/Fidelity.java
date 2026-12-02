package sh.rikka.client.fidelity;

import sh.rikka.client.core.event.EventBus;
import sh.rikka.client.fidelity.items.CreativeTabsLifecycle;
import sh.rikka.client.fidelity.visual.BlockStateCaches;
import sh.rikka.client.fidelity.visual.LegacyUnicodeFont;

public final class Fidelity {
	private Fidelity() {
	}

	public static void subscribe(EventBus events) {
		events.subscribe(new BlockStateCaches());
		events.subscribe(new LegacyUnicodeFont());
		events.subscribe(new CreativeTabsLifecycle());
	}
}
