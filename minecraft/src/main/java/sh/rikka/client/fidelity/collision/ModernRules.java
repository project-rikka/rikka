package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.level.block.EndPortalBlock;
import net.minecraft.world.level.block.FenceGateBlock;
import net.minecraft.world.level.block.FireBlock;
import net.minecraft.world.level.block.FlowerBedBlock;
import net.minecraft.world.level.block.HangingRootsBlock;
import net.minecraft.world.level.block.LiquidBlock;
import net.minecraft.world.level.block.PitcherCropBlock;
import net.minecraft.world.level.block.SkullBlock;
import net.minecraft.world.level.block.SoulSandBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.DoubleBlockHalf;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

final class ModernRules {
	private static final VoxelShape END_PORTAL_1_8 = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 0.0625F, 1.0F);
	private static final VoxelShape END_PORTAL_1_16 = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 0.75F, 1.0F);
	private static final VoxelShape FLOWER_BED_1_20 = Boxes.box(0.0F, 0.0F, 0.0F, 1.0F, 0.1875F, 1.0F);
	private static final VoxelShape HANGING_ROOTS_1_17 = pixels(4.0, 9.0, 4.0, 12.0, 16.0, 12.0);
	private static final VoxelShape SKULL = Boxes.box(0.25F, 0.0F, 0.25F, 0.75F, 0.5F, 0.75F);
	private static final VoxelShape PITCHER_BULB = pixels(5.0, -1.0, 5.0, 11.0, 3.0, 11.0);
	private static final VoxelShape PITCHER_CROP = pixels(3.0, -1.0, 3.0, 13.0, 5.0, 13.0);
	private static final VoxelShape PITCHER_UPPER_GROWN = pixels(3.0, 0.0, 3.0, 13.0, 15.0, 13.0);
	private static final VoxelShape PITCHER_LOWER_GROWN = pixels(3.0, -1.0, 3.0, 13.0, 16.0, 13.0);
	private static final VoxelShape[] PITCHER_UPPER = {pixels(3.0, 0.0, 3.0, 13.0, 11.0, 13.0), PITCHER_UPPER_GROWN};
	private static final VoxelShape[] PITCHER_LOWER = {
		PITCHER_BULB,
		pixels(3.0, -1.0, 3.0, 13.0, 14.0, 13.0),
		PITCHER_LOWER_GROWN,
		PITCHER_LOWER_GROWN,
		PITCHER_LOWER_GROWN
	};
	private static final int PITCHER_FULL_AGE = 4;

	private ModernRules() {
	}

	static void register(ShapeBook book) {
		if (book.atMost(ProtocolVersion.v1_12_2)) {
			book.add(FireBlock.class, state -> StateShapes.outline(Shapes.block()));
		} else if (book.atMost(ProtocolVersion.v1_15_2)) {
			book.add(FireBlock.class, state -> StateShapes.outline(Shapes.empty()));
		}
		if (book.atMost(ProtocolVersion.v1_8)) {
			book.add(EndPortalBlock.class, state -> StateShapes.outline(END_PORTAL_1_8));
		} else if (book.atMost(ProtocolVersion.v1_16_4)) {
			book.add(EndPortalBlock.class, state -> StateShapes.outline(END_PORTAL_1_16));
		}
		if (book.atMost(ProtocolVersion.v1_15_2)) {
			book.add(LiquidBlock.class, state -> StateShapes.collision(Shapes.empty()));
		}
		if (book.between(ProtocolVersion.v1_14, ProtocolVersion.v1_15_2)) {
			book.add(SoulSandBlock.class, state -> StateShapes.support(LegacyShapes.modernCollision(state)));
		}
		if (book.between(ProtocolVersion.v1_13, ProtocolVersion.v1_19_1)) {
			book.add(FenceGateBlock.class, state -> StateShapes.support(LegacyShapes.modernCollision(state)));
		}
		if (book.atMost(ProtocolVersion.v1_17_1)) {
			book.add(HangingRootsBlock.class, state -> StateShapes.outline(HANGING_ROOTS_1_17));
		}
		if (book.atMost(ProtocolVersion.v1_20)) {
			book.add(FlowerBedBlock.class, state -> StateShapes.outline(FLOWER_BED_1_20));
		}
		if (book.atMost(ProtocolVersion.v1_21_4)) {
			book.add(PitcherCropBlock.class, ModernRules::pitcherCrop);
		}
		if (book.atMost(ProtocolVersion.v26_2)) {
			book.add(SkullBlock.class, state -> ((SkullBlock) state.getBlock()).getType() == SkullBlock.Types.DRAGON ? StateShapes.outline(SKULL) : null);
		}
	}

	private static VoxelShape pixels(double minX, double minY, double minZ, double maxX, double maxY, double maxZ) {
		return Boxes.box(minX / 16.0, minY / 16.0, minZ / 16.0, maxX / 16.0, maxY / 16.0, maxZ / 16.0);
	}

	private static StateShapes pitcherCrop(BlockState state) {
		int age = state.getValue(PitcherCropBlock.AGE);
		boolean upper = state.getValue(PitcherCropBlock.HALF) == DoubleBlockHalf.UPPER;
		VoxelShape outline = upper
			? PITCHER_UPPER[Math.min(Math.abs(PITCHER_FULL_AGE - (age + 1)), PITCHER_UPPER.length - 1)]
			: PITCHER_LOWER[age];
		VoxelShape collision;
		if (age == 0) {
			collision = PITCHER_BULB;
		} else {
			collision = upper ? Shapes.empty() : PITCHER_CROP;
		}
		return StateShapes.of(outline, collision);
	}
}
