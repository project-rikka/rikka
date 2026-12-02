package sh.rikka.client.game.event;

import java.util.OptionalInt;
import net.minecraft.client.player.LocalPlayer;
import sh.rikka.client.core.event.Event;

public record HurtEvent(LocalPlayer player, OptionalInt attackerId) implements Event {
}
