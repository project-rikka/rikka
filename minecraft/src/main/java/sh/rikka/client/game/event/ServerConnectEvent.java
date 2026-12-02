package sh.rikka.client.game.event;

import sh.rikka.client.core.event.Event;

public record ServerConnectEvent(String host, int port, boolean transfer) implements Event {
}
