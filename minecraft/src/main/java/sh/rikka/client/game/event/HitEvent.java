package sh.rikka.client.game.event;

import sh.rikka.client.core.event.Event;

public record HitEvent(int targetId, double reach) implements Event {
}
