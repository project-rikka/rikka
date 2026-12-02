package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.level.block.BaseTorchBlock;
import net.minecraft.world.level.block.CropBlock;
import net.minecraft.world.level.block.DoublePlantBlock;
import net.minecraft.world.level.block.DryVegetationBlock;
import net.minecraft.world.level.block.FlowerBlock;
import net.minecraft.world.level.block.HorizontalDirectionalBlock;
import net.minecraft.world.level.block.LeverBlock;
import net.minecraft.world.level.block.MushroomBlock;
import net.minecraft.world.level.block.NetherWartBlock;
import net.minecraft.world.level.block.RedstoneWallTorchBlock;
import net.minecraft.world.level.block.SaplingBlock;
import net.minecraft.world.level.block.StemBlock;
import net.minecraft.world.level.block.StructureVoidBlock;
import net.minecraft.world.level.block.TallGrassBlock;
import net.minecraft.world.level.block.TripWireHookBlock;
import net.minecraft.world.level.block.VineBlock;
import net.minecraft.world.level.block.WallTorchBlock;
import net.minecraft.world.level.block.FaceAttachedHorizontalDirectionalBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.AttachFace;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

final class PlantRules {
	private static final VoxelShape CROP_1_8 = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 0.25F, 1.0F);
	private static final VoxelShape GRASS = Boxes.column(0.4F, 0.0F, 0.8F);
	private static final VoxelShape BUSH = Boxes.box(0.3F, 0.0F, 0.3F, 0.7F, 0.6F, 0.7F);
	private static final VoxelShape FLOWER = Boxes.column(0.2F, 0.0F, 0.2F * 3.0F);
	private static final VoxelShape MUSHROOM = Boxes.column(0.2F, 0.0F, 0.2F * 2.0F);
	private static final VoxelShape STANDING_TORCH = Boxes.box(0.4F, 0.0F, 0.4F, 0.6F, 0.6F, 0.6F);
	private static final VoxelShape STANDING_TORCH_1_7 = Boxes.column(0.15F, 0.0F, 0.6F);
	private static final VoxelShape LEVER_FLOOR = Boxes.column(0.25F, 0.0F, 0.6F);
	private static final VoxelShape LEVER_CEILING = Boxes.column(0.25F, 0.4F, 1.0F);
	private static final VoxelShape[] STEMS = stems();
	private static final float TORCH_HALF_WIDTH = 0.15F;
	private static final float TORCH_DEPTH = TORCH_HALF_WIDTH * 2.0F;
	private static final float LEVER_HALF_WIDTH = 0.1875F;
	private static final float LEVER_DEPTH = LEVER_HALF_WIDTH * 2.0F;
	private static final float WALL_MOUNT_MIN_Y = 0.2F;
	private static final float WALL_MOUNT_MAX_Y = 0.8F;
	private static final float STEM_HALF_WIDTH = 0.125F;
	private static final VoxelShape STRUCTURE_VOID = Boxes.box(0.3, 0.3, 0.3, 0.7, 0.7, 0.7);
	private static final float VINE_THICKNESS = 0.0625F;
	private static final VoxelShape VINE_UP = Boxes.box(0.0F, 1.0F - VINE_THICKNESS, 0.0F, 1.0F, 1.0F, 1.0F);
	private static final VoxelShape VINE_WEST = Boxes.box(0.0F, 0.0F, 0.0F, VINE_THICKNESS, 1.0F, 1.0F);
	private static final VoxelShape VINE_EAST = Boxes.box(1.0F - VINE_THICKNESS, 0.0F, 0.0F, 1.0F, 1.0F, 1.0F);
	private static final VoxelShape VINE_NORTH = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 1.0F, VINE_THICKNESS);
	private static final VoxelShape VINE_SOUTH = Boxes.box(0.0F, 0.0F, 1.0F - VINE_THICKNESS, 1.0F, 1.0F, 1.0F);

	private PlantRules() {
	}

	static void register(ShapeBook book) {
		if (book.atMost(ProtocolVersion.v1_8)) {
			book.add(CropBlock.class, state -> StateShapes.outline(CROP_1_8));
			book.add(NetherWartBlock.class, state -> StateShapes.outline(CROP_1_8));
			book.add(TripWireHookBlock.class, PlantRules::tripWireHook);
			book.add(DoublePlantBlock.class, state -> StateShapes.outline(Shapes.block()));
		} else if (book.atMost(ProtocolVersion.v1_12_2)) {
			book.add(DoublePlantBlock.class, state -> StateShapes.outline(BUSH));
		}
		if (book.atMost(ProtocolVersion.v1_12_2)) {
			book.add(SaplingBlock.class, state -> StateShapes.outline(GRASS));
			book.add(TallGrassBlock.class, state -> StateShapes.outline(GRASS));
			book.add(DryVegetationBlock.class, state -> StateShapes.outline(GRASS));
			book.add(FlowerBlock.class, state -> StateShapes.outline(FLOWER));
			book.add(MushroomBlock.class, state -> StateShapes.outline(MUSHROOM));
			book.add(StemBlock.class, state -> StateShapes.outline(STEMS[state.getValue(StemBlock.AGE)]));
			VoxelShape standing = book.atMost(ProtocolVersion.v1_7_6) ? STANDING_TORCH_1_7 : STANDING_TORCH;
			book.add(BaseTorchBlock.class, state -> torch(state, standing));
			book.add(LeverBlock.class, PlantRules::lever);
			book.add(StructureVoidBlock.class, state -> StateShapes.outline(STRUCTURE_VOID));
			boolean upIgnoredWithSides = book.atMost(ProtocolVersion.v1_8);
			book.add(VineBlock.class, state -> vine(state, upIgnoredWithSides));
		}
	}

	private static VoxelShape[] stems() {
		VoxelShape[] shapes = new VoxelShape[StemBlock.MAX_AGE + 1];
		for (int age = 0; age < shapes.length; age++) {
			shapes[age] = Boxes.column(STEM_HALF_WIDTH, 0.0F, (age * 2 + 2) / 16.0F);
		}
		return shapes;
	}

	private static StateShapes torch(BlockState state, VoxelShape standing) {
		if (state.getBlock() instanceof WallTorchBlock || state.getBlock() instanceof RedstoneWallTorchBlock) {
			return StateShapes.outline(Boxes.onWall(
				state.getValue(HorizontalDirectionalBlock.FACING),
				TORCH_DEPTH,
				TORCH_HALF_WIDTH,
				WALL_MOUNT_MIN_Y,
				WALL_MOUNT_MAX_Y
			));
		}
		return StateShapes.outline(standing);
	}

	private static StateShapes lever(BlockState state) {
		AttachFace face = state.getValue(FaceAttachedHorizontalDirectionalBlock.FACE);
		return StateShapes.outline(switch (face) {
			case FLOOR -> LEVER_FLOOR;
			case CEILING -> LEVER_CEILING;
			case WALL -> Boxes.onWall(
				state.getValue(HorizontalDirectionalBlock.FACING),
				LEVER_DEPTH,
				LEVER_HALF_WIDTH,
				WALL_MOUNT_MIN_Y,
				WALL_MOUNT_MAX_Y
			);
		});
	}

	private static StateShapes tripWireHook(BlockState state) {
		return StateShapes.outline(Boxes.onWall(
			state.getValue(HorizontalDirectionalBlock.FACING),
			LEVER_DEPTH,
			LEVER_HALF_WIDTH,
			WALL_MOUNT_MIN_Y,
			WALL_MOUNT_MAX_Y
		));
	}

	private static StateShapes vine(BlockState state, boolean upIgnoredWithSides) {
		boolean north = state.getValue(VineBlock.NORTH);
		boolean east = state.getValue(VineBlock.EAST);
		boolean south = state.getValue(VineBlock.SOUTH);
		boolean west = state.getValue(VineBlock.WEST);
		boolean up = state.getValue(VineBlock.UP);
		int sides = (north ? 1 : 0) + (east ? 1 : 0) + (south ? 1 : 0) + (west ? 1 : 0);
		boolean countsUp = up && (!upIgnoredWithSides || sides == 0);
		if (sides + (countsUp ? 1 : 0) != 1) {
			return StateShapes.outline(Shapes.block());
		}
		if (countsUp) {
			return StateShapes.outline(VINE_UP);
		}
		if (north) {
			return StateShapes.outline(VINE_NORTH);
		}
		if (east) {
			return StateShapes.outline(VINE_EAST);
		}
		if (south) {
			return StateShapes.outline(VINE_SOUTH);
		}
		return StateShapes.outline(VINE_WEST);
	}
}
