package sh.rikka.client.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.BaseRailBlock;
import net.minecraft.world.level.block.BasePressurePlateBlock;
import net.minecraft.world.level.block.BaseTorchBlock;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.ButtonBlock;
import net.minecraft.world.level.block.CactusBlock;
import net.minecraft.world.level.block.CarpetBlock;
import net.minecraft.world.level.block.CarvedPumpkinBlock;
import net.minecraft.world.level.block.ChestBlock;
import net.minecraft.world.level.block.ChorusFlowerBlock;
import net.minecraft.world.level.block.ChorusPlantBlock;
import net.minecraft.world.level.block.DoublePlantBlock;
import net.minecraft.world.level.block.FenceBlock;
import net.minecraft.world.level.block.FenceGateBlock;
import net.minecraft.world.level.block.HopperBlock;
import net.minecraft.world.level.block.LadderBlock;
import net.minecraft.world.level.block.LeverBlock;
import net.minecraft.world.level.block.PumpkinBlock;
import net.minecraft.world.level.block.SlabBlock;
import net.minecraft.world.level.block.SnowLayerBlock;
import net.minecraft.world.level.block.StairBlock;
import net.minecraft.world.level.block.TrapDoorBlock;
import net.minecraft.world.level.block.TripWireHookBlock;
import net.minecraft.world.level.block.VegetationBlock;
import net.minecraft.world.level.block.VineBlock;
import net.minecraft.world.level.block.WallTorchBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.ChestType;
import net.minecraft.world.phys.shapes.CollisionContext;
import sh.rikka.client.fidelity.collision.LegacyBlockProperties;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyPlacement {
	private static final int SNOW_ON_SNOW_LAYERS_1_12 = 8;
	private static final int SNOW_ON_SNOW_LAYERS_1_8 = 7;
	private static final int MAX_DOUBLE_CHEST_NEIGHBOURS = 1;

	private LegacyPlacement() {
	}

	public static boolean appliesTo(Block block) {
		return !LegacyBlockClasses.placedBySpecialItem(block);
	}

	public static boolean canPlaceBlockOnSide(Level level, BlockPos clicked, Direction side, Block block) {
		BlockState clickedState = level.getBlockState(clicked);
		BlockPos pos = clicked;
		Direction face = side;
		if (clickedState.getBlock() instanceof SnowLayerBlock) {
			face = Direction.UP;
		} else if (!clickedState.canBeReplaced()) {
			pos = clicked.relative(side);
		}
		return mayPlace(level, pos, face, block);
	}

	private static boolean mayPlace(Level level, BlockPos pos, Direction face, Block block) {
		BlockState placed = block.defaultBlockState();
		if (!level.isUnobstructed(placed, pos, CollisionContext.empty())) {
			return false;
		}
		BlockState there = level.getBlockState(pos);
		if (block == Blocks.ANVIL && LegacyBlockClasses.isDecoration(there.getBlock())) {
			return true;
		}
		return there.canBeReplaced() && canPlaceOnSide(level, pos, face, block, placed);
	}

	private static boolean canPlaceOnSide(Level level, BlockPos pos, Direction face, Block block, BlockState placed) {
		boolean upTo18 = ServerVersion.atMost(ProtocolVersion.v1_8);
		return switch (block) {
			case SnowLayerBlock ignored -> upTo18 ? snowSurvives1_8(level, pos) : snowSurvives1_12(level, pos);
			case VineBlock ignored -> upTo18 ? vineAttaches1_8(level, pos, face) : vineAttaches1_12(level, pos, face);
			case LadderBlock ignored -> upTo18 ? anyHorizontalNeighbour(level, pos) : ladderAttaches1_12(level, pos, face);
			case ButtonBlock ignored -> upTo18 ? attaches1_8(level, pos, face.getOpposite()) : attaches1_12(level, pos, face);
			case LeverBlock ignored -> upTo18 ? attaches1_8(level, pos, face.getOpposite()) : attaches1_12(level, pos, face);
			case TripWireHookBlock ignored -> hookAttaches(level, pos, face, upTo18);
			case TrapDoorBlock ignored -> !upTo18 || trapDoorAttaches1_8(level, pos, face);
			case PumpkinBlock ignored -> topSolid(level, pos.below());
			case CarvedPumpkinBlock ignored -> topSolid(level, pos.below());
			case FenceGateBlock ignored -> materialSolid(level.getBlockState(pos.below()));
			case DoublePlantBlock ignored -> placed.canSurvive(level, pos) && level.getBlockState(pos.above()).isAir();
			case ChestBlock ignored -> chestFits(level, pos, block);
			case BaseTorchBlock ignored -> torchAttaches(level, pos, block);
			case VegetationBlock ignored -> placed.canSurvive(level, pos);
			case CactusBlock ignored -> placed.canSurvive(level, pos);
			case CarpetBlock ignored -> !level.getBlockState(pos.below()).isAir();
			case BaseRailBlock ignored -> topSolid(level, pos.below());
			case BasePressurePlateBlock ignored -> topSolid(level, pos.below()) || level.getBlockState(pos.below()).getBlock() instanceof FenceBlock;
			case ChorusPlantBlock ignored -> placed.canSurvive(level, pos);
			case ChorusFlowerBlock ignored -> placed.canSurvive(level, pos);
			default -> true;
		};
	}

	@SuppressWarnings("deprecation")
	private static boolean materialSolid(BlockState state) {
		return state.isSolid();
	}

	private static boolean topSolid(Level level, BlockPos pos) {
		return LegacyBlockProperties.solidTop(ServerVersion.current(), level.getBlockState(pos));
	}

	private static boolean normalCube(Level level, BlockPos pos) {
		return LegacyBlockProperties.normalCube(level.getBlockState(pos));
	}

	private static boolean solidFace(Level level, BlockPos support, Direction face) {
		BlockState state = level.getBlockState(support);
		return !LegacyBlockProperties.refusesAttachment(state.getBlock()) && state.isFaceSturdy(level, support, face);
	}

	private static boolean snowSurvives1_8(Level level, BlockPos pos) {
		BlockState below = level.getBlockState(pos.below());
		if (below.is(Blocks.ICE) || below.is(Blocks.PACKED_ICE)) {
			return false;
		}
		if (LegacyMaterial.of(below.getBlock()) == LegacyMaterial.LEAVES) {
			return true;
		}
		if (below.getBlock() instanceof SnowLayerBlock) {
			return below.getValue(SnowLayerBlock.LAYERS) >= SNOW_ON_SNOW_LAYERS_1_8;
		}
		return LegacyBlockProperties.opaqueCube(below) && materialSolid(below);
	}

	private static boolean snowSurvives1_12(Level level, BlockPos pos) {
		BlockState below = level.getBlockState(pos.below());
		if (below.is(Blocks.ICE) || below.is(Blocks.PACKED_ICE) || below.is(Blocks.BARRIER)) {
			return false;
		}
		return below.isFaceSturdy(level, pos.below(), Direction.UP)
			|| LegacyMaterial.of(below.getBlock()) == LegacyMaterial.LEAVES
			|| below.getBlock() instanceof SnowLayerBlock && below.getValue(SnowLayerBlock.LAYERS) == SNOW_ON_SNOW_LAYERS_1_12;
	}

	private static boolean vineAttaches1_8(Level level, BlockPos pos, Direction face) {
		if (face == Direction.UP) {
			return fullMovementBlocking(level, pos.above());
		}
		return face.getAxis().isHorizontal() && fullMovementBlocking(level, pos.relative(face.getOpposite()));
	}

	private static boolean fullMovementBlocking(Level level, BlockPos pos) {
		BlockState state = level.getBlockState(pos);
		return LegacyBlockProperties.fullCube(state) && materialSolid(state);
	}

	private static boolean vineAttaches1_12(Level level, BlockPos pos, Direction face) {
		if (!face.getAxis().isHorizontal() || !solidFace(level, pos.relative(face.getOpposite()), face)) {
			return false;
		}
		BlockState above = level.getBlockState(pos.above());
		return above.isAir() || above.is(Blocks.VINE) || solidFace(level, pos.above(), Direction.UP);
	}

	private static boolean anyHorizontalNeighbour(Level level, BlockPos pos) {
		for (Direction direction : Direction.Plane.HORIZONTAL) {
			if (normalCube(level, pos.relative(direction))) {
				return true;
			}
		}
		return false;
	}

	private static boolean ladderAttaches1_12(Level level, BlockPos pos, Direction face) {
		return solidFace(level, pos.west(), face) || solidFace(level, pos.east(), face) || solidFace(level, pos.north(), face) || solidFace(level, pos.south(), face);
	}

	private static boolean attaches1_8(Level level, BlockPos pos, Direction toward) {
		if (toward == Direction.DOWN) {
			return topSolid(level, pos.below());
		}
		return normalCube(level, pos.relative(toward));
	}

	private static boolean attaches1_12(Level level, BlockPos pos, Direction face) {
		BlockPos support = pos.relative(face.getOpposite());
		BlockState state = level.getBlockState(support);
		boolean solid = state.isFaceSturdy(level, support, face);
		if (face == Direction.UP) {
			return state.getBlock() instanceof HopperBlock || !LegacyBlockProperties.refusesTopAttachment(state.getBlock()) && solid;
		}
		return !LegacyBlockProperties.refusesAttachment(state.getBlock()) && solid;
	}

	private static boolean hookAttaches(Level level, BlockPos pos, Direction face, boolean upTo18) {
		if (!face.getAxis().isHorizontal()) {
			return false;
		}
		BlockPos support = pos.relative(face.getOpposite());
		if (upTo18) {
			return normalCube(level, support);
		}
		return solidFace(level, support, face) && !level.getBlockState(support).isSignalSource();
	}

	private static boolean trapDoorAttaches1_8(Level level, BlockPos pos, Direction face) {
		if (face.getAxis().isVertical()) {
			return false;
		}
		BlockState support = level.getBlockState(pos.relative(face.getOpposite()));
		return LegacyBlockProperties.opaqueMaterial(support) && LegacyBlockProperties.fullCube(support)
			|| support.is(Blocks.GLOWSTONE)
			|| support.getBlock() instanceof SlabBlock
			|| support.getBlock() instanceof StairBlock;
	}

	private static boolean chestFits(Level level, BlockPos pos, Block chest) {
		int neighbours = 0;
		for (Direction direction : Direction.Plane.HORIZONTAL) {
			BlockState neighbour = level.getBlockState(pos.relative(direction));
			if (neighbour.getBlock() == chest) {
				if (neighbour.getValue(ChestBlock.TYPE) != ChestType.SINGLE) {
					return false;
				}
				neighbours++;
			}
		}
		return neighbours <= MAX_DOUBLE_CHEST_NEIGHBOURS;
	}

	private static boolean torchAttaches(Level level, BlockPos pos, Block torch) {
		Block wall = torch == Blocks.REDSTONE_TORCH ? Blocks.REDSTONE_WALL_TORCH : torch == Blocks.SOUL_TORCH ? Blocks.SOUL_WALL_TORCH : Blocks.WALL_TORCH;
		if (torch.defaultBlockState().canSurvive(level, pos)) {
			return true;
		}
		for (Direction direction : Direction.Plane.HORIZONTAL) {
			if (wall.defaultBlockState().setValue(WallTorchBlock.FACING, direction).canSurvive(level, pos)) {
				return true;
			}
		}
		return false;
	}
}
