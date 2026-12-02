package sh.rikka.client.core.mod;

import sh.rikka.client.core.event.Event;

public record ModToggleEvent(Mod mod, boolean enabled) implements Event {
}
