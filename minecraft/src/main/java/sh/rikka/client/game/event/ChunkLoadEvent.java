package sh.rikka.client.game.event;

import sh.rikka.client.core.event.Event;

public record ChunkLoadEvent(int chunkX, int chunkZ) implements Event {
}
