package sh.rikka.client.fidelity.visual;

import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import sh.rikka.client.core.event.EventHandler;
import sh.rikka.client.protocol.ServerVersionEvent;

public final class BlockStateCaches {
	@EventHandler
	private void onServerVersion(ServerVersionEvent event) {
		for (BlockState state : Block.BLOCK_STATE_REGISTRY) {
			state.initCache();
		}
	}
}
