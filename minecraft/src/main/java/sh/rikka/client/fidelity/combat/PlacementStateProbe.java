package sh.rikka.client.fidelity.combat;

import net.minecraft.world.item.context.BlockPlaceContext;
import net.minecraft.world.level.block.state.BlockState;
import org.jspecify.annotations.Nullable;

public interface PlacementStateProbe {
	@Nullable BlockState rikka$placementState(BlockPlaceContext context);
}
