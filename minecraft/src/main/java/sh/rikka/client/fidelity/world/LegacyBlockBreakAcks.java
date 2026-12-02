package sh.rikka.client.fidelity.world;

import com.viaversion.viaversion.api.minecraft.BlockPosition;
import net.minecraft.client.Minecraft;
import net.minecraft.core.BlockPos;
import net.minecraft.network.protocol.game.ServerboundPlayerActionPacket;
import net.minecraft.world.level.block.state.BlockState;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.fidelity.combat.BlockBreakAcknowledgements;

public final class LegacyBlockBreakAcks {
	private static final int START_DESTROY_BLOCK = 0;
	private static final int ABORT_DESTROY_BLOCK = 1;
	private static final int STOP_DESTROY_BLOCK = 2;

	private LegacyBlockBreakAcks() {
	}

	public static void deliver(BlockPosition position, int stateId, int actionId, boolean accepted) {
		ServerboundPlayerActionPacket.Action action = action(actionId);
		if (action == null) {
			RikkaClient.LOGGER.warn("ignoring block break acknowledgement with unknown action {}", actionId);
			return;
		}
		BlockState state = LegacyBlockStates.fromServer1_18_2(stateId);
		if (state == null) {
			return;
		}
		BlockPos pos = new BlockPos(position.x(), position.y(), position.z());
		Minecraft.getInstance().execute(() -> BlockBreakAcknowledgements.acknowledge(pos, state, action, accepted));
	}

	private static ServerboundPlayerActionPacket.@Nullable Action action(int id) {
		return switch (id) {
			case START_DESTROY_BLOCK -> ServerboundPlayerActionPacket.Action.START_DESTROY_BLOCK;
			case ABORT_DESTROY_BLOCK -> ServerboundPlayerActionPacket.Action.ABORT_DESTROY_BLOCK;
			case STOP_DESTROY_BLOCK -> ServerboundPlayerActionPacket.Action.STOP_DESTROY_BLOCK;
			default -> null;
		};
	}
}
