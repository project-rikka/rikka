package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.world.entity.vehicle.boat.AbstractBoat;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.FenceGateBlock;
import net.minecraft.world.level.block.HopperBlock;
import net.minecraft.world.level.block.HorizontalDirectionalBlock;
import net.minecraft.world.level.block.LilyPadBlock;
import net.minecraft.world.level.block.SlabBlock;
import net.minecraft.world.level.block.SnowLayerBlock;
import net.minecraft.world.level.block.StairBlock;
import net.minecraft.world.level.block.TripWireBlock;
import net.minecraft.world.level.block.WallBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.Half;
import net.minecraft.world.level.block.state.properties.SlabType;
import net.minecraft.world.phys.shapes.CollisionContext;
import net.minecraft.world.phys.shapes.EntityCollisionContext;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

final class ContextRules {
	private static final float GATE_MIN = 0.375F;
	private static final float GATE_MAX = 0.625F;
	private static final float GATE_IN_WALL_HEIGHT = 0.8125F;
	private static final VoxelShape GATE_ALONG_Z = Boxes.box(0.0F, 0.0F, GATE_MIN, 1.0F, 1.0F, GATE_MAX);
	private static final VoxelShape GATE_ALONG_X = Boxes.box(GATE_MIN, 0.0F, 0.0F, GATE_MAX, 1.0F, 1.0F);
	private static final VoxelShape GATE_IN_WALL_ALONG_Z = Boxes.box(0.0F, 0.0F, GATE_MIN, 1.0F, GATE_IN_WALL_HEIGHT, GATE_MAX);
	private static final VoxelShape GATE_IN_WALL_ALONG_X = Boxes.box(GATE_MIN, 0.0F, 0.0F, GATE_MAX, GATE_IN_WALL_HEIGHT, 1.0F);
	private static final VoxelShape LILY_PAD_1_8 = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 0.015625F, 1.0F);
	private static final VoxelShape LILY_PAD_1_9 = Boxes.box(0.0625F, 0.0F, 0.0625F, 0.9375F, 0.09375F, 0.9375F);
	private static final VoxelShape WIRE_RESTING = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 0.09375F, 1.0F);
	private static final VoxelShape WIRE_HANGING = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 0.5F, 1.0F);
	private static final VoxelShape WIRE_TAUT = Boxes.box(0.0F, 0.0625F, 0.0F, 1.0F, 0.15625F, 1.0F);
	private static final int SNOW_SOLID_TOP_LAYERS = 7;

	private ContextRules() {
	}

	static void register(ShapeBook book) {
		if (book.between(ProtocolVersion.v1_9, ProtocolVersion.v1_12_2)) {
			book.add(FenceGateBlock.class, ContextRules::fenceGate);
		}
		if (book.atMost(ProtocolVersion.v1_12_2)) {
			VoxelShape lilyPad = book.atMost(ProtocolVersion.v1_8) ? LILY_PAD_1_8 : LILY_PAD_1_9;
			book.add(LilyPadBlock.class, state -> lilyPad(lilyPad));
		}
		if (book.atMost(ProtocolVersion.v1_8)) {
			book.add(TripWireBlock.class, ContextRules::tripWire);
		}
	}

	private static StateShapes fenceGate(BlockState state) {
		boolean alongZ = state.getValue(HorizontalDirectionalBlock.FACING).getAxis() == Direction.Axis.Z;
		Direction first = alongZ ? Direction.WEST : Direction.NORTH;
		return StateShapes.outlineAt((level, pos, context) -> {
			boolean inWall = level.getBlockState(pos.relative(first)).getBlock() instanceof WallBlock
				|| level.getBlockState(pos.relative(first.getOpposite())).getBlock() instanceof WallBlock;
			if (alongZ) {
				return inWall ? GATE_IN_WALL_ALONG_Z : GATE_ALONG_Z;
			}
			return inWall ? GATE_IN_WALL_ALONG_X : GATE_ALONG_X;
		});
	}

	private static StateShapes lilyPad(VoxelShape shape) {
		return StateShapes.of(shape, shape).withCollisionAt((level, pos, context) -> collidesWithLilyPad(context) ? shape : Shapes.empty());
	}

	private static boolean collidesWithLilyPad(CollisionContext context) {
		return !(context instanceof EntityCollisionContext entityContext && entityContext.getEntity() instanceof AbstractBoat);
	}

	private static StateShapes tripWire(BlockState state) {
		boolean attached = state.getValue(TripWireBlock.ATTACHED);
		return StateShapes.outlineAt((level, pos, context) -> {
			if (hasSolidTopSurface(level, pos.below())) {
				return WIRE_RESTING;
			}
			return attached ? WIRE_TAUT : WIRE_HANGING;
		});
	}

	private static boolean hasSolidTopSurface(BlockGetter level, BlockPos pos) {
		if (level == EmptyBlockGetter.INSTANCE) {
			return false;
		}
		BlockState state = level.getBlockState(pos);
		if (state.canOcclude() && isFullCube(state)) {
			return true;
		}
		if (state.getBlock() instanceof StairBlock) {
			return state.getValue(StairBlock.HALF) == Half.TOP;
		}
		if (state.getBlock() instanceof SlabBlock) {
			return state.getValue(SlabBlock.TYPE) == SlabType.TOP;
		}
		if (state.getBlock() instanceof HopperBlock) {
			return true;
		}
		return state.is(Blocks.SNOW) && state.getValue(SnowLayerBlock.LAYERS) == SNOW_SOLID_TOP_LAYERS;
	}

	private static boolean isFullCube(BlockState state) {
		return Block.isShapeFullBlock(LegacyShapes.modernOutline(state));
	}
}
