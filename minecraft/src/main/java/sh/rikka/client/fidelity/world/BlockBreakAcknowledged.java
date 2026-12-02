package sh.rikka.client.fidelity.world;

import net.minecraft.core.BlockPos;
import net.minecraft.network.protocol.game.ServerboundPlayerActionPacket;
import net.minecraft.world.level.block.state.BlockState;
import sh.rikka.client.core.event.Event;

public record BlockBreakAcknowledged(BlockPos pos, BlockState state, ServerboundPlayerActionPacket.Action action, boolean accepted) implements Event {
}
