package sh.rikka.client.game.event;

import net.minecraft.core.BlockPos;
import sh.rikka.client.core.event.Event;

public record BlockUpdateEvent(BlockPos pos) implements Event {
}
