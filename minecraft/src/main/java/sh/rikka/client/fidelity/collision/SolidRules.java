package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.Direction;
import net.minecraft.world.level.block.AbstractCauldronBlock;
import net.minecraft.world.level.block.AnvilBlock;
import net.minecraft.world.level.block.BaseRailBlock;
import net.minecraft.world.level.block.BedBlock;
import net.minecraft.world.level.block.BrewingStandBlock;
import net.minecraft.world.level.block.CarpetBlock;
import net.minecraft.world.level.block.CocoaBlock;
import net.minecraft.world.level.block.DirectionalBlock;
import net.minecraft.world.level.block.EndPortalFrameBlock;
import net.minecraft.world.level.block.FarmlandBlock;
import net.minecraft.world.level.block.HopperBlock;
import net.minecraft.world.level.block.HorizontalDirectionalBlock;
import net.minecraft.world.level.block.LadderBlock;
import net.minecraft.world.level.block.RedstoneWireBlock;
import net.minecraft.world.level.block.SnowLayerBlock;
import net.minecraft.world.level.block.piston.PistonHeadBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.shapes.BooleanOp;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

final class SolidRules {
	private static final float PIXEL = 1.0F / 16.0F;
	private static final double FLOOR_THICKNESS = 0.00001 / 16.0;
	private static final VoxelShape FLOOR = Boxes.box(0.0, -FLOOR_THICKNESS, 0.0, 1.0, 0.0, 1.0);
	private static final VoxelShape[] SNOW_COLLISION = snowCollision();
	private static final VoxelShape ANVIL_ALONG_X = Boxes.box(0.0F, 0.0F, 0.125F, 1.0F, 1.0F, 0.875F);
	private static final VoxelShape ANVIL_ALONG_Z = Boxes.box(0.125F, 0.0F, 0.0F, 0.875F, 1.0F, 1.0F);
	private static final VoxelShape CAULDRON_COLLISION = Boxes.union(
		Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 0.3125F, 1.0F),
		Boxes.box(0.0F, 0.0F, 0.0F, 0.125F, 1.0F, 1.0F),
		Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 1.0F, 0.125F),
		Boxes.box(0.875F, 0.0F, 0.0F, 1.0F, 1.0F, 1.0F),
		Boxes.box(0.0F, 0.0F, 0.875F, 1.0F, 1.0F, 1.0F)
	);
	private static final VoxelShape CAULDRON_1_13 = Shapes.join(Shapes.block(), Boxes.box(0.125F, 0.25F, 0.125F, 0.875F, 1.0F, 0.875F), BooleanOp.ONLY_FIRST);
	private static final VoxelShape HOPPER_COLLISION = Shapes.join(
		Shapes.block(),
		Boxes.box(0.125F, 0.625F, 0.125F, 0.875F, 1.0F, 0.875F),
		BooleanOp.ONLY_FIRST
	);
	private static final VoxelShape BREWING_BASE = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 0.125F, 1.0F);
	private static final VoxelShape BREWING_COLLISION = Shapes.or(
		BREWING_BASE,
		Boxes.box(0.4375F, 0.0F, 0.4375F, 0.5625F, 0.875F, 0.5625F)
	);
	private static final VoxelShape PORTAL_FRAME = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 0.8125F, 1.0F);
	private static final VoxelShape PORTAL_FRAME_WITH_EYE = Shapes.or(
		PORTAL_FRAME,
		Boxes.box(0.3125F, 0.8125F, 0.3125F, 0.6875F, 1.0F, 0.6875F)
	);
	private static final VoxelShape BED = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 0.5625F, 1.0F);
	private static final VoxelShape FLAT_WIRE = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 0.0625F, 1.0F);
	private static final float LADDER_THICKNESS = 0.125F;
	private static final float RAIL_SLOPE_1_8 = 0.625F;
	private static final float RAIL_SLOPE_1_9 = 2.5F * PIXEL;
	private static final float HEAD_THICKNESS = 0.25F;

	private SolidRules() {
	}

	static void register(ShapeBook book) {
		if (book.atMost(ProtocolVersion.v1_7_6)) {
			book.add(CarpetBlock.class, state -> StateShapes.collision(FLOOR));
		}
		if (book.atMost(ProtocolVersion.v1_8)) {
			book.add(LadderBlock.class, SolidRules::ladder);
			book.add(RedstoneWireBlock.class, state -> StateShapes.outline(FLAT_WIRE));
		}
		if (book.atMost(ProtocolVersion.v1_9_3)) {
			book.add(FarmlandBlock.class, state -> StateShapes.collision(Shapes.block()));
		}
		if (book.between(ProtocolVersion.v1_9, ProtocolVersion.v1_10)) {
			book.add(CocoaBlock.class, SolidRules::cocoa);
		}
		if (book.atMost(ProtocolVersion.v1_12_2)) {
			book.add(AnvilBlock.class, SolidRules::anvil);
			book.add(AbstractCauldronBlock.class, state -> StateShapes.of(Shapes.block(), CAULDRON_COLLISION));
			book.add(HopperBlock.class, state -> StateShapes.of(Shapes.block(), HOPPER_COLLISION));
			book.add(BrewingStandBlock.class, state -> StateShapes.of(BREWING_BASE, BREWING_COLLISION));
			book.add(EndPortalFrameBlock.class, SolidRules::endPortalFrame);
			book.add(SnowLayerBlock.class, state -> StateShapes.collision(SNOW_COLLISION[state.getValue(SnowLayerBlock.LAYERS) - 1]));
			boolean arms = book.atMost(ProtocolVersion.v1_8);
			boolean longArm = book.atMost(ProtocolVersion.v1_10);
			book.add(PistonHeadBlock.class, state -> pistonHead(state, arms, longArm));
		}
		if (book.between(ProtocolVersion.v1_13, ProtocolVersion.v1_13_2)) {
			book.add(AbstractCauldronBlock.class, state -> StateShapes.of(CAULDRON_1_13, CAULDRON_1_13));
		}
		if (book.atMost(ProtocolVersion.v1_13_2)) {
			book.add(BedBlock.class, state -> StateShapes.of(BED, BED));
		}
		if (book.atMost(ProtocolVersion.v1_10)) {
			book.add(BaseRailBlock.class, state -> rail(state, book));
		}
	}

	private static VoxelShape[] snowCollision() {
		VoxelShape[] shapes = new VoxelShape[SnowLayerBlock.MAX_HEIGHT];
		shapes[0] = FLOOR;
		for (int layers = 1; layers < shapes.length; layers++) {
			shapes[layers] = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, layers * 0.125F, 1.0F);
		}
		return shapes;
	}

	private static StateShapes ladder(BlockState state) {
		VoxelShape shape = switch (state.getValue(LadderBlock.FACING)) {
			case NORTH -> Boxes.box(0.0F, 0.0F, 1.0F - LADDER_THICKNESS, 1.0F, 1.0F, 1.0F);
			case SOUTH -> Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 1.0F, LADDER_THICKNESS);
			case WEST -> Boxes.box(1.0F - LADDER_THICKNESS, 0.0F, 0.0F, 1.0F, 1.0F, 1.0F);
			default -> Boxes.box(0.0F, 0.0F, 0.0F, LADDER_THICKNESS, 1.0F, 1.0F);
		};
		return StateShapes.of(shape, shape);
	}

	private static StateShapes anvil(BlockState state) {
		VoxelShape shape = state.getValue(HorizontalDirectionalBlock.FACING).getAxis() == Direction.Axis.X ? ANVIL_ALONG_X : ANVIL_ALONG_Z;
		return StateShapes.of(shape, shape);
	}

	private static StateShapes endPortalFrame(BlockState state) {
		return StateShapes.of(PORTAL_FRAME, state.getValue(EndPortalFrameBlock.HAS_EYE) ? PORTAL_FRAME_WITH_EYE : PORTAL_FRAME);
	}

	private static StateShapes rail(BlockState state, ShapeBook book) {
		BaseRailBlock block = (BaseRailBlock) state.getBlock();
		if (!state.getValue(block.getShapeProperty()).isSlope()) {
			return null;
		}
		if (book.atMost(ProtocolVersion.v1_8)) {
			return StateShapes.outline(Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, RAIL_SLOPE_1_8, 1.0F));
		}
		if (book.atMost(ProtocolVersion.v1_9_3)) {
			return StateShapes.outline(Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, RAIL_SLOPE_1_9, 1.0F));
		}
		return StateShapes.outline(Shapes.block());
	}

	private static StateShapes pistonHead(BlockState state, boolean withArm, boolean longArm) {
		Direction facing = state.getValue(DirectionalBlock.FACING);
		VoxelShape head = switch (facing) {
			case DOWN -> Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, HEAD_THICKNESS, 1.0F);
			case UP -> Boxes.box(0.0F, 1.0F - HEAD_THICKNESS, 0.0F, 1.0F, 1.0F, 1.0F);
			case NORTH -> Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 1.0F, HEAD_THICKNESS);
			case SOUTH -> Boxes.box(0.0F, 0.0F, 1.0F - HEAD_THICKNESS, 1.0F, 1.0F, 1.0F);
			case WEST -> Boxes.box(0.0F, 0.0F, 0.0F, HEAD_THICKNESS, 1.0F, 1.0F);
			case EAST -> Boxes.box(1.0F - HEAD_THICKNESS, 0.0F, 0.0F, 1.0F, 1.0F, 1.0F);
		};
		if (!withArm) {
			return StateShapes.of(head, LegacyShapes.modernOutline(longArm ? state.setValue(PistonHeadBlock.SHORT, false) : state));
		}
		VoxelShape core = switch (facing) {
			case DOWN -> Boxes.box(0.375F, 0.25F, 0.375F, 0.625F, 1.0F, 0.625F);
			case UP -> Boxes.box(0.375F, 0.0F, 0.375F, 0.625F, 0.75F, 0.625F);
			case NORTH -> Boxes.box(0.25F, 0.375F, 0.25F, 0.75F, 0.625F, 1.0F);
			case SOUTH -> Boxes.box(0.25F, 0.375F, 0.0F, 0.75F, 0.625F, 0.75F);
			case WEST -> Boxes.box(0.375F, 0.25F, 0.25F, 0.625F, 0.75F, 1.0F);
			case EAST -> Boxes.box(0.0F, 0.375F, 0.25F, 0.75F, 0.625F, 0.75F);
		};
		return StateShapes.of(head, Shapes.or(head, core));
	}

	private static StateShapes cocoa(BlockState state) {
		if (state.getValue(CocoaBlock.AGE) != CocoaBlock.MAX_AGE) {
			return null;
		}
		VoxelShape shape = LegacyShapes.modernOutline(state.setValue(CocoaBlock.AGE, CocoaBlock.MAX_AGE - 1));
		return StateShapes.of(shape, shape);
	}
}
