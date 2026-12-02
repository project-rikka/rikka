package sh.rikka.client.game.event;

import net.minecraft.client.player.LocalPlayer;
import sh.rikka.client.core.event.Event;

public record JumpEvent(LocalPlayer player) implements Event {
}
