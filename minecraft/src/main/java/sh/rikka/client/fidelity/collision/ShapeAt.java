package sh.rikka.client.fidelity.collision;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.phys.shapes.CollisionContext;
import net.minecraft.world.phys.shapes.VoxelShape;

@FunctionalInterface
interface ShapeAt {
	VoxelShape at(BlockGetter level, BlockPos pos, CollisionContext context);
}
