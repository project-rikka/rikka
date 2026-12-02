package sh.rikka.client.fidelity.items;

import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.game.event.DisconnectEvent;
import sh.rikka.client.game.event.TickEvent;
import sh.rikka.client.protocol.ServerVersionEvent;

public final class CreativeTabsLifecycle {
	@EventHandler
	private void onTick(TickEvent.Post event) {
		LegacyCreativeTabs.prepare();
	}

	@EventHandler
	private void onServerVersion(ServerVersionEvent event) {
		LegacyCreativeTabs.reset();
	}

	@EventHandler
	private void onDisconnect(DisconnectEvent event) {
		LegacyCreativeTabs.reset();
	}
}
