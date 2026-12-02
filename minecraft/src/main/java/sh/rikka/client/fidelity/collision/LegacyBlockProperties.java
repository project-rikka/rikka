package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.level.block.AbstractCauldronBlock;
import net.minecraft.world.level.block.BarrierBlock;
import net.minecraft.world.level.block.BeaconBlock;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.ChorusFlowerBlock;
import net.minecraft.world.level.block.HalfTransparentBlock;
import net.minecraft.world.level.block.HopperBlock;
import net.minecraft.world.level.block.IceBlock;
import net.minecraft.world.level.block.LeavesBlock;
import net.minecraft.world.level.block.ShulkerBoxBlock;
import net.minecraft.world.level.block.SlabBlock;
import net.minecraft.world.level.block.SnowLayerBlock;
import net.minecraft.world.level.block.SpawnerBlock;
import net.minecraft.world.level.block.StainedGlassBlock;
import net.minecraft.world.level.block.StairBlock;
import net.minecraft.world.level.block.TntBlock;
import net.minecraft.world.level.block.TransparentBlock;
import net.minecraft.world.level.block.TrapDoorBlock;
import net.minecraft.world.level.block.WebBlock;
import net.minecraft.world.level.block.piston.MovingPistonBlock;
import net.minecraft.world.level.block.piston.PistonBaseBlock;
import net.minecraft.world.level.block.piston.PistonHeadBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.Half;
import net.minecraft.world.level.block.state.properties.SlabType;

public final class LegacyBlockProperties {
	private static final int SOLID_TOP_SNOW_LAYERS = 8;
	private static final int SOLID_TOP_SNOW_LAYERS_1_8 = 7;

	private LegacyBlockProperties() {
	}

	public static boolean solidTop(ProtocolVersion version, BlockState state) {
		if (opaqueMaterial(state) && fullCube(state)) {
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
		if (state.is(Blocks.SNOW)) {
			int layers = version.betweenInclusive(ProtocolVersion.v1_8, ProtocolVersion.v1_10) ? SOLID_TOP_SNOW_LAYERS_1_8 : SOLID_TOP_SNOW_LAYERS;
			return state.getValue(SnowLayerBlock.LAYERS) == layers;
		}
		return false;
	}

	public static boolean normalCube(BlockState state) {
		return opaqueMaterial(state) && fullCube(state) && !state.isSignalSource();
	}

	public static boolean refusesAttachment(Block block) {
		return refusesTopAttachment(block) || block == Blocks.PISTON || block == Blocks.STICKY_PISTON || block == Blocks.PISTON_HEAD;
	}

	public static boolean refusesTopAttachment(Block block) {
		return block instanceof ShulkerBoxBlock
			|| block instanceof LeavesBlock
			|| block instanceof TrapDoorBlock
			|| block instanceof StainedGlassBlock
			|| block instanceof BeaconBlock
			|| block instanceof AbstractCauldronBlock
			|| block == Blocks.GLASS
			|| block == Blocks.GLOWSTONE
			|| block == Blocks.ICE
			|| block == Blocks.SEA_LANTERN;
	}

	public static boolean opaqueMaterial(BlockState state) {
		Block block = state.getBlock();
		return LegacyShapes.hasCollision(state)
			&& !(block instanceof LeavesBlock
				|| block instanceof TransparentBlock
				|| block == Blocks.GLOWSTONE
				|| block == Blocks.SEA_LANTERN
				|| block instanceof BeaconBlock
				|| block instanceof TntBlock
				|| block instanceof IceBlock
				|| block instanceof ChorusFlowerBlock
				|| block instanceof SnowLayerBlock);
	}

	public static boolean fullCube(BlockState state) {
		Block block = state.getBlock();
		return LegacyShapes.hasFullOutline(state) && LegacyShapes.hasCollision(state)
			&& !(block instanceof PistonBaseBlock
				|| block instanceof PistonHeadBlock
				|| block instanceof MovingPistonBlock
				|| block instanceof BeaconBlock
				|| block instanceof TransparentBlock
				|| block instanceof WebBlock
				|| block instanceof SnowLayerBlock
				|| block instanceof ShulkerBoxBlock);
	}

	public static boolean opaqueCube(BlockState state) {
		Block block = state.getBlock();
		return LegacyShapes.hasFullOutline(state) && LegacyShapes.hasCollision(state)
			&& !(block instanceof LeavesBlock
				|| block instanceof HalfTransparentBlock
				|| block instanceof BarrierBlock
				|| block instanceof SpawnerBlock
				|| block instanceof BeaconBlock
				|| block instanceof PistonBaseBlock
				|| block instanceof PistonHeadBlock
				|| block instanceof MovingPistonBlock
				|| block instanceof WebBlock
				|| block instanceof SnowLayerBlock);
	}
}
