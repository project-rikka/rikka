package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.EmptyBlockGetter;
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

final class ConnectionRules {
	private static final float FENCE_MIN = 0.375F;
	private static final float FENCE_MAX = 0.625F;
	private static final float FENCE_COLLISION_HEIGHT = 1.5F;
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
	private static final int NORTH = 1;
	private static final int EAST = 2;
	private static final int SOUTH = 4;
	private static final int WEST = 8;
	private static final int MASKS = 16;
	private static final Direction[] SIDES = {Direction.NORTH, Direction.EAST, Direction.SOUTH, Direction.WEST};
	private static final int[] SIDE_BITS = {NORTH, EAST, SOUTH, WEST};
	private static final VoxelShape[] FENCE_OUTLINES = fenceOutlines();
	private static final VoxelShape[] FENCE_COLLISIONS = fenceCollisions();
	private static final VoxelShape[] PANE_OUTLINES = paneOutlines(false);
	private static final VoxelShape[] PANE_OUTLINES_1_8 = paneOutlines(true);
	private static final VoxelShape[] PANE_COLLISIONS = paneUnionCollisions();
	private static final VoxelShape[] PANE_COLLISIONS_1_8 = paneHalfCollisions();

	private ConnectionRules() {
	}

	static void register(ShapeBook book) {
		ProtocolVersion version = book.version();
		boolean outlineEra = book.atMost(ProtocolVersion.v1_12_2);
		boolean legacy = book.atMost(ProtocolVersion.v1_8);
		if (outlineEra) {
			book.add(FenceBlock.class, state -> fence(version, state));
			book.add(ChorusPlantBlock.class, ConnectionRules::chorusPlant);
			float lineHeight = legacy ? WALL_LINE_HEIGHT_1_8 : WALL_LINE_HEIGHT_1_9;
			VoxelShape[] wallOutlines = wallShapes(lineHeight, false);
			VoxelShape[] wallCollisions = wallShapes(lineHeight, true);
			book.add(WallBlock.class, state -> wall(version, state, wallOutlines, wallCollisions));
		}
		if (book.between(ProtocolVersion.v1_9, ProtocolVersion.v1_15_2)) {
			book.add(RedstoneWireBlock.class, ConnectionRules::redstoneWire);
		}
		if (legacy) {
			book.add(FenceGateBlock.class, ConnectionRules::fenceGate);
		}
		if (book.atMost(ProtocolVersion.v1_15_2)) {
			book.add(IronBarsBlock.class, state -> pane(version, state, outlineEra, legacy));
			book.add(TransparentBlock.class, state -> StateShapes.visual(LegacyShapes.modernCollision(state)));
		}
	}

	private static int stateMask(boolean north, boolean east, boolean south, boolean west) {
		return (north ? NORTH : 0) | (east ? EAST : 0) | (south ? SOUTH : 0) | (west ? WEST : 0);
	}

	private static int fenceStateMask(BlockState state) {
		return stateMask(
			state.getValue(CrossCollisionBlock.NORTH),
			state.getValue(CrossCollisionBlock.EAST),
			state.getValue(CrossCollisionBlock.SOUTH),
			state.getValue(CrossCollisionBlock.WEST)
		);
	}

	private static int connections(ProtocolVersion version, BlockState self, BlockGetter level, BlockPos pos, Kind kind) {
		int mask = 0;
		for (int index = 0; index < SIDES.length; index++) {
			Direction side = SIDES[index];
			BlockPos neighborPos = pos.relative(side);
			BlockState neighbor = level.getBlockState(neighborPos);
			Direction neighborFace = side.getOpposite();
			boolean faceSolid = neighbor.isFaceSturdy(level, neighborPos, neighborFace);
			boolean connects = switch (kind) {
				case FENCE -> LegacyConnections.fence(version, self, neighbor, faceSolid, neighborFace, false);
				case WALL -> LegacyConnections.wall(version, neighbor, faceSolid, neighborFace, false);
				case PANE -> LegacyConnections.pane(version, neighbor, faceSolid, false);
			};
			if (connects) {
				mask |= SIDE_BITS[index];
			}
		}
		return mask;
	}

	private static StateShapes connected(
		ProtocolVersion version,
		BlockState state,
		Kind kind,
		int stateMask,
		VoxelShape[] outlines,
		VoxelShape[] collisions
	) {
		return StateShapes.of(outlines[stateMask], collisions[stateMask])
			.withOutlineAt((level, pos, context) -> level == EmptyBlockGetter.INSTANCE
				? outlines[stateMask]
				: outlines[connections(version, state, level, pos, kind)])
			.withCollisionAt((level, pos, context) -> level == EmptyBlockGetter.INSTANCE
				? collisions[stateMask]
				: collisions[connections(version, state, level, pos, kind)]);
	}

	private static StateShapes fence(ProtocolVersion version, BlockState state) {
		return connected(version, state, Kind.FENCE, fenceStateMask(state), FENCE_OUTLINES, FENCE_COLLISIONS);
	}

	private static VoxelShape[] fenceOutlines() {
		VoxelShape[] shapes = new VoxelShape[MASKS];
		for (int mask = 0; mask < MASKS; mask++) {
			shapes[mask] = Boxes.box(
				(mask & WEST) != 0 ? 0.0F : FENCE_MIN,
				0.0F,
				(mask & NORTH) != 0 ? 0.0F : FENCE_MIN,
				(mask & EAST) != 0 ? 1.0F : FENCE_MAX,
				1.0F,
				(mask & SOUTH) != 0 ? 1.0F : FENCE_MAX
			);
		}
		return shapes;
	}

	private static VoxelShape[] fenceCollisions() {
		VoxelShape[] shapes = new VoxelShape[MASKS];
		for (int mask = 0; mask < MASKS; mask++) {
			VoxelShape shape = Boxes.box(FENCE_MIN, 0.0F, FENCE_MIN, FENCE_MAX, FENCE_COLLISION_HEIGHT, FENCE_MAX);
			if ((mask & NORTH) != 0) {
				shape = Shapes.or(shape, Boxes.box(FENCE_MIN, 0.0F, 0.0F, FENCE_MAX, FENCE_COLLISION_HEIGHT, FENCE_MIN));
			}
			if ((mask & EAST) != 0) {
				shape = Shapes.or(shape, Boxes.box(FENCE_MAX, 0.0F, FENCE_MIN, 1.0F, FENCE_COLLISION_HEIGHT, FENCE_MAX));
			}
			if ((mask & SOUTH) != 0) {
				shape = Shapes.or(shape, Boxes.box(FENCE_MIN, 0.0F, FENCE_MAX, FENCE_MAX, FENCE_COLLISION_HEIGHT, 1.0F));
			}
			if ((mask & WEST) != 0) {
				shape = Shapes.or(shape, Boxes.box(0.0F, 0.0F, FENCE_MIN, FENCE_MIN, FENCE_COLLISION_HEIGHT, FENCE_MAX));
			}
			shapes[mask] = shape;
		}
		return shapes;
	}

	private static StateShapes fenceGate(BlockState state) {
		boolean alongZ = state.getValue(HorizontalDirectionalBlock.FACING).getAxis() == Direction.Axis.Z;
		return StateShapes.outline(alongZ
			? Boxes.box(0.0F, 0.0F, FENCE_MIN, 1.0F, 1.0F, FENCE_MAX)
			: Boxes.box(FENCE_MIN, 0.0F, 0.0F, FENCE_MAX, 1.0F, 1.0F));
	}

	private static StateShapes wall(ProtocolVersion version, BlockState state, VoxelShape[] outlines, VoxelShape[] collisions) {
		int stateMask = stateMask(
			state.getValue(WallBlock.NORTH) != WallSide.NONE,
			state.getValue(WallBlock.EAST) != WallSide.NONE,
			state.getValue(WallBlock.SOUTH) != WallSide.NONE,
			state.getValue(WallBlock.WEST) != WallSide.NONE
		);
		return connected(version, state, Kind.WALL, stateMask, outlines, collisions);
	}

	private static VoxelShape[] wallShapes(float lineHeight, boolean collision) {
		VoxelShape[] shapes = new VoxelShape[MASKS];
		for (int mask = 0; mask < MASKS; mask++) {
			boolean north = (mask & NORTH) != 0;
			boolean east = (mask & EAST) != 0;
			boolean south = (mask & SOUTH) != 0;
			boolean west = (mask & WEST) != 0;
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
			shapes[mask] = Boxes.box(minX, 0.0F, minZ, maxX, collision ? WALL_COLLISION_HEIGHT : height, maxZ);
		}
		return shapes;
	}

	private static StateShapes pane(ProtocolVersion version, BlockState state, boolean outlineEra, boolean legacy) {
		StateShapes shapes;
		VoxelShape visual;
		if (outlineEra) {
			int stateMask = stateMask(
				state.getValue(CrossCollisionBlock.NORTH),
				state.getValue(CrossCollisionBlock.EAST),
				state.getValue(CrossCollisionBlock.SOUTH),
				state.getValue(CrossCollisionBlock.WEST)
			);
			VoxelShape[] outlines = legacy ? PANE_OUTLINES_1_8 : PANE_OUTLINES;
			VoxelShape[] collisions = legacy ? PANE_COLLISIONS_1_8 : PANE_COLLISIONS;
			shapes = connected(version, state, Kind.PANE, stateMask, outlines, collisions);
			visual = collisions[stateMask];
		} else {
			shapes = StateShapes.visual(LegacyShapes.modernCollision(state));
			visual = null;
		}
		return visual == null ? shapes : shapes.withVisual(visual);
	}

	private static VoxelShape[] paneOutlines(boolean legacy) {
		VoxelShape[] shapes = new VoxelShape[MASKS];
		for (int mask = 0; mask < MASKS; mask++) {
			shapes[mask] = legacy && mask == 0
				? Shapes.block()
				: Boxes.box(
					(mask & WEST) != 0 ? 0.0F : PANE_MIN,
					0.0F,
					(mask & NORTH) != 0 ? 0.0F : PANE_MIN,
					(mask & EAST) != 0 ? 1.0F : PANE_MAX,
					1.0F,
					(mask & SOUTH) != 0 ? 1.0F : PANE_MAX
				);
		}
		return shapes;
	}

	private static VoxelShape[] paneUnionCollisions() {
		VoxelShape[] shapes = new VoxelShape[MASKS];
		for (int mask = 0; mask < MASKS; mask++) {
			VoxelShape shape = Boxes.box(PANE_MIN, 0.0F, PANE_MIN, PANE_MAX, 1.0F, PANE_MAX);
			if ((mask & NORTH) != 0) {
				shape = Shapes.or(shape, Boxes.box(PANE_MIN, 0.0F, 0.0F, PANE_MAX, 1.0F, PANE_MAX));
			}
			if ((mask & SOUTH) != 0) {
				shape = Shapes.or(shape, Boxes.box(PANE_MIN, 0.0F, PANE_MIN, PANE_MAX, 1.0F, 1.0F));
			}
			if ((mask & EAST) != 0) {
				shape = Shapes.or(shape, Boxes.box(PANE_MIN, 0.0F, PANE_MIN, 1.0F, 1.0F, PANE_MAX));
			}
			if ((mask & WEST) != 0) {
				shape = Shapes.or(shape, Boxes.box(0.0F, 0.0F, PANE_MIN, PANE_MAX, 1.0F, PANE_MAX));
			}
			shapes[mask] = shape;
		}
		return shapes;
	}

	private static VoxelShape[] paneHalfCollisions() {
		VoxelShape[] shapes = new VoxelShape[MASKS];
		for (int mask = 0; mask < MASKS; mask++) {
			boolean north = (mask & NORTH) != 0;
			boolean east = (mask & EAST) != 0;
			boolean south = (mask & SOUTH) != 0;
			boolean west = (mask & WEST) != 0;
			boolean connected = mask != 0;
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
			shapes[mask] = shape;
		}
		return shapes;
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

	private enum Kind {
		FENCE,
		WALL,
		PANE
	}
}
