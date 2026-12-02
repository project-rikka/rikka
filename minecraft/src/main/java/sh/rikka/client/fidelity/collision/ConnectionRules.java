package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.Direction;
import net.minecraft.world.level.block.ChorusPlantBlock;
import net.minecraft.world.level.block.CrossCollisionBlock;
import net.minecraft.world.level.block.FenceBlock;
import net.minecraft.world.level.block.FenceGateBlock;
import net.minecraft.world.level.block.HorizontalDirectionalBlock;
import net.minecraft.world.level.block.IronBarsBlock;
import net.minecraft.world.level.block.PipeBlock;
import net.minecraft.world.level.block.RedstoneWireBlock;
import net.minecraft.world.level.block.TransparentBlock;
import net.minecraft.world.level.block.WallBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.RedstoneSide;
import net.minecraft.world.level.block.state.properties.WallSide;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;
import org.jspecify.annotations.Nullable;

final class ConnectionRules {
	private static final float FENCE_MIN = 0.375F;
	private static final float FENCE_MAX = 0.625F;
	private static final float WALL_MIN = 0.25F;
	private static final float WALL_MAX = 0.75F;
	private static final float WALL_LINE_MIN = 0.3125F;
	private static final float WALL_LINE_MAX = 0.6875F;
	private static final float WALL_LINE_HEIGHT_1_8 = 0.8125F;
	private static final float WALL_LINE_HEIGHT_1_9 = 0.875F;
	private static final float WALL_COLLISION_HEIGHT = 1.5F;
	private static final float PANE_MIN = 0.4375F;
	private static final float PANE_MAX = 0.5625F;
	private static final float HALF = 0.5F;
	private static final float WIRE_MIN = 0.1875F;
	private static final float WIRE_MAX = 0.8125F;
	private static final float WIRE_HEIGHT = 0.0625F;
	private static final float CHORUS_MIN = 0.1875F;
	private static final float CHORUS_MAX = 0.8125F;

	private ConnectionRules() {
	}

	static void register(ShapeBook book) {
		boolean outlineEra = book.atMost(ProtocolVersion.v1_12_2);
		boolean legacy = book.atMost(ProtocolVersion.v1_8);
		if (outlineEra) {
			book.add(FenceBlock.class, ConnectionRules::fence);
			book.add(ChorusPlantBlock.class, ConnectionRules::chorusPlant);
			float lineHeight = legacy ? WALL_LINE_HEIGHT_1_8 : WALL_LINE_HEIGHT_1_9;
			book.add(WallBlock.class, state -> wall(state, lineHeight));
		}
		if (book.between(ProtocolVersion.v1_9, ProtocolVersion.v1_12_2)) {
			book.add(RedstoneWireBlock.class, ConnectionRules::redstoneWire);
		}
		if (legacy) {
			book.add(FenceGateBlock.class, ConnectionRules::fenceGate);
		}
		if (book.atMost(ProtocolVersion.v1_15_2)) {
			book.add(IronBarsBlock.class, state -> pane(state, outlineEra, legacy));
			book.add(TransparentBlock.class, state -> StateShapes.visual(LegacyShapes.modernCollision(state)));
		}
	}

	private static StateShapes fence(BlockState state) {
		boolean north = state.getValue(CrossCollisionBlock.NORTH);
		boolean east = state.getValue(CrossCollisionBlock.EAST);
		boolean south = state.getValue(CrossCollisionBlock.SOUTH);
		boolean west = state.getValue(CrossCollisionBlock.WEST);
		return StateShapes.outline(Boxes.box(
			west ? 0.0F : FENCE_MIN,
			0.0F,
			north ? 0.0F : FENCE_MIN,
			east ? 1.0F : FENCE_MAX,
			1.0F,
			south ? 1.0F : FENCE_MAX
		));
	}

	private static StateShapes fenceGate(BlockState state) {
		boolean alongZ = state.getValue(HorizontalDirectionalBlock.FACING).getAxis() == Direction.Axis.Z;
		return StateShapes.outline(alongZ
			? Boxes.box(0.0F, 0.0F, FENCE_MIN, 1.0F, 1.0F, FENCE_MAX)
			: Boxes.box(FENCE_MIN, 0.0F, 0.0F, FENCE_MAX, 1.0F, 1.0F));
	}

	private static StateShapes wall(BlockState state, float lineHeight) {
		boolean north = state.getValue(WallBlock.NORTH) != WallSide.NONE;
		boolean east = state.getValue(WallBlock.EAST) != WallSide.NONE;
		boolean south = state.getValue(WallBlock.SOUTH) != WallSide.NONE;
		boolean west = state.getValue(WallBlock.WEST) != WallSide.NONE;
		float minX = west ? 0.0F : WALL_MIN;
		float maxX = east ? 1.0F : WALL_MAX;
		float minZ = north ? 0.0F : WALL_MIN;
		float maxZ = south ? 1.0F : WALL_MAX;
		float height = 1.0F;
		if (north && south && !west && !east) {
			height = lineHeight;
			minX = WALL_LINE_MIN;
			maxX = WALL_LINE_MAX;
		} else if (!north && !south && west && east) {
			height = lineHeight;
			minZ = WALL_LINE_MIN;
			maxZ = WALL_LINE_MAX;
		}
		return StateShapes.of(
			Boxes.box(minX, 0.0F, minZ, maxX, height, maxZ),
			Boxes.box(minX, 0.0F, minZ, maxX, WALL_COLLISION_HEIGHT, maxZ)
		);
	}

	private static StateShapes pane(BlockState state, boolean outlineEra, boolean legacy) {
		boolean north = state.getValue(CrossCollisionBlock.NORTH);
		boolean east = state.getValue(CrossCollisionBlock.EAST);
		boolean south = state.getValue(CrossCollisionBlock.SOUTH);
		boolean west = state.getValue(CrossCollisionBlock.WEST);
		VoxelShape outline = null;
		if (outlineEra) {
			boolean connected = north || east || south || west;
			outline = connected || !legacy
				? Boxes.box(
					west ? 0.0F : PANE_MIN,
					0.0F,
					north ? 0.0F : PANE_MIN,
					east ? 1.0F : PANE_MAX,
					1.0F,
					south ? 1.0F : PANE_MAX
				)
				: Shapes.block();
		}
		@Nullable VoxelShape collision = legacy ? paneCollision(north, east, south, west) : null;
		VoxelShape visual = collision != null ? collision : LegacyShapes.modernCollision(state);
		return new StateShapes(outline, collision, visual, null, null, null, null);
	}

	private static VoxelShape paneCollision(boolean north, boolean east, boolean south, boolean west) {
		boolean connected = north || east || south || west;
		VoxelShape shape = Shapes.empty();
		if ((!west || !east) && connected) {
			if (west) {
				shape = Shapes.or(shape, Boxes.box(0.0F, 0.0F, PANE_MIN, HALF, 1.0F, PANE_MAX));
			} else if (east) {
				shape = Shapes.or(shape, Boxes.box(HALF, 0.0F, PANE_MIN, 1.0F, 1.0F, PANE_MAX));
			}
		} else {
			shape = Shapes.or(shape, Boxes.box(0.0F, 0.0F, PANE_MIN, 1.0F, 1.0F, PANE_MAX));
		}
		if ((!north || !south) && connected) {
			if (north) {
				shape = Shapes.or(shape, Boxes.box(PANE_MIN, 0.0F, 0.0F, PANE_MAX, 1.0F, HALF));
			} else if (south) {
				shape = Shapes.or(shape, Boxes.box(PANE_MIN, 0.0F, HALF, PANE_MAX, 1.0F, 1.0F));
			}
		} else {
			shape = Shapes.or(shape, Boxes.box(PANE_MIN, 0.0F, 0.0F, PANE_MAX, 1.0F, 1.0F));
		}
		return shape;
	}

	private static StateShapes redstoneWire(BlockState state) {
		boolean north = state.getValue(RedstoneWireBlock.NORTH) != RedstoneSide.NONE;
		boolean east = state.getValue(RedstoneWireBlock.EAST) != RedstoneSide.NONE;
		boolean south = state.getValue(RedstoneWireBlock.SOUTH) != RedstoneSide.NONE;
		boolean west = state.getValue(RedstoneWireBlock.WEST) != RedstoneSide.NONE;
		return StateShapes.outline(Boxes.box(
			west ? 0.0F : WIRE_MIN,
			0.0F,
			north ? 0.0F : WIRE_MIN,
			east ? 1.0F : WIRE_MAX,
			WIRE_HEIGHT,
			south ? 1.0F : WIRE_MAX
		));
	}

	private static StateShapes chorusPlant(BlockState state) {
		return StateShapes.outline(Boxes.box(
			state.getValue(PipeBlock.WEST) ? 0.0F : CHORUS_MIN,
			state.getValue(PipeBlock.DOWN) ? 0.0F : CHORUS_MIN,
			state.getValue(PipeBlock.NORTH) ? 0.0F : CHORUS_MIN,
			state.getValue(PipeBlock.EAST) ? 1.0F : CHORUS_MAX,
			state.getValue(PipeBlock.UP) ? 1.0F : CHORUS_MAX,
			state.getValue(PipeBlock.SOUTH) ? 1.0F : CHORUS_MAX
		));
	}
}
