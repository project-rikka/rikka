package sh.rikka.client.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.InsideBlockEffectApplier;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyInsideBlocks {
	private static final double OLD_MARGIN = 0.001;
	private static final double MARGIN = 1.0E-7;
	private static final int SINGLE_STEP = 0;

	private LegacyInsideBlocks() {
	}

	public static boolean appliesTo(Entity entity) {
		return ServerVersion.atMost(ProtocolVersion.v1_21) && entity.isLocalInstanceAuthoritative();
	}

	public static void check(Entity entity, InsideBlockEffectApplier.StepBasedCollector collector) {
		double margin = ServerVersion.atMost(ProtocolVersion.v1_19_1) ? OLD_MARGIN : MARGIN;
		AABB box = entity.getBoundingBox().deflate(margin);
		BlockPos min = BlockPos.containing(box.minX, box.minY, box.minZ);
		BlockPos max = BlockPos.containing(box.maxX, box.maxY, box.maxZ);
		Level level = entity.level();
		if (!loaded(level, min, max)) {
			return;
		}
		BlockPos.MutableBlockPos pos = new BlockPos.MutableBlockPos();
		collector.advanceStep(SINGLE_STEP);
		for (int x = min.getX(); x <= max.getX(); x++) {
			for (int y = min.getY(); y <= max.getY(); y++) {
				for (int z = min.getZ(); z <= max.getZ(); z++) {
					if (!entity.isAlive()) {
						collector.applyAndClear(entity);
						return;
					}
					pos.set(x, y, z);
					BlockState state = level.getBlockState(pos);
					if (state.isAir()) {
						continue;
					}
					if (inside(entity, level, pos, state, box)) {
						state.entityInside(level, pos, entity, collector, true);
					}
					FluidState fluid = state.getFluidState();
					if (!fluid.isEmpty()) {
						fluid.entityInside(level, pos, entity, collector);
					}
				}
			}
		}
		collector.applyAndClear(entity);
	}

	private static boolean loaded(Level level, BlockPos min, BlockPos max) {
		for (int chunkX = SectionPos.blockToSectionCoord(min.getX()); chunkX <= SectionPos.blockToSectionCoord(max.getX()); chunkX++) {
			for (int chunkZ = SectionPos.blockToSectionCoord(min.getZ()); chunkZ <= SectionPos.blockToSectionCoord(max.getZ()); chunkZ++) {
				if (!level.getChunkSource().hasChunk(chunkX, chunkZ)) {
					return false;
				}
			}
		}
		return true;
	}

	private static boolean inside(Entity entity, Level level, BlockPos pos, BlockState state, AABB box) {
		VoxelShape shape = state.getEntityInsideCollisionShape(level, pos, entity);
		return shape == Shapes.block() || shape.move(pos).toAabbs().stream().anyMatch(box::intersects);
	}
}
