package sh.rikka.client.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.Direction;
import net.minecraft.world.level.block.ShulkerBoxBlock;
import net.minecraft.world.level.block.AbstractCauldronBlock;
import net.minecraft.world.level.block.BeaconBlock;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.ConduitBlock;
import net.minecraft.world.level.block.FenceBlock;
import net.minecraft.world.level.block.FenceGateBlock;
import net.minecraft.world.level.block.FrostedIceBlock;
import net.minecraft.world.level.block.IronBarsBlock;
import net.minecraft.world.level.block.LeavesBlock;
import net.minecraft.world.level.block.StainedGlassBlock;
import net.minecraft.world.level.block.TntBlock;
import net.minecraft.world.level.block.WallBlock;
import net.minecraft.world.level.block.state.BlockState;

public final class LegacyConnections {
	private LegacyConnections() {
	}

	public static boolean fence(ProtocolVersion version, BlockState self, BlockState neighbor, boolean faceSolid, Direction neighborFace, boolean modern) {
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_15)) {
			return modern;
		}
		boolean sameFence = neighbor.getBlock() instanceof FenceBlock && neighbor.is(Blocks.NETHER_BRICK_FENCE) == self.is(Blocks.NETHER_BRICK_FENCE);
		boolean gate = neighbor.getBlock() instanceof FenceGateBlock && FenceGateBlock.connectsToDirection(neighbor, neighborFace);
		if (version.newerThan(ProtocolVersion.v1_14)) {
			return !exception(version, neighbor) && faceSolid || sameFence || gate;
		}
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_13)) {
			return !fenceException13(neighbor) && faceSolid || sameFence || gate;
		}
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_12)) {
			return !fenceException12(neighbor) && faceSolid || sameFence || gate;
		}
		boolean anyGate = neighbor.getBlock() instanceof FenceGateBlock;
		boolean bareFence = neighbor.getBlock() instanceof FenceBlock && neighbor.is(Blocks.NETHER_BRICK_FENCE) == self.is(Blocks.NETHER_BRICK_FENCE);
		if (version.newerThan(ProtocolVersion.v1_7_6)) {
			return !neighbor.is(Blocks.BARRIER) && (bareFence || anyGate || connectsAsSolid(neighbor));
		}
		return bareFence || anyGate || connectsAsSolid(neighbor);
	}

	public static boolean wall(ProtocolVersion version, BlockState neighbor, boolean faceSolid, Direction neighborFace, boolean modern) {
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_16)) {
			return modern;
		}
		boolean wall = neighbor.getBlock() instanceof WallBlock;
		boolean gate = neighbor.getBlock() instanceof FenceGateBlock && FenceGateBlock.connectsToDirection(neighbor, neighborFace);
		if (version.newerThan(ProtocolVersion.v1_14)) {
			return wall || !exception(version, neighbor) && faceSolid || gate;
		}
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_13)) {
			return !fenceException13(neighbor) && faceSolid || wall || gate;
		}
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_12)) {
			return !fenceException12(neighbor) && faceSolid || wall || gate;
		}
		boolean anyGate = neighbor.getBlock() instanceof FenceGateBlock;
		if (version.newerThan(ProtocolVersion.v1_7_6)) {
			return !neighbor.is(Blocks.BARRIER) && (wall || anyGate || connectsAsSolid(neighbor));
		}
		return wall || anyGate || connectsAsSolid(neighbor);
	}

	public static boolean pane(ProtocolVersion version, BlockState neighbor, boolean faceSolid, boolean modern) {
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_16)) {
			return modern;
		}
		boolean pane = neighbor.getBlock() instanceof IronBarsBlock;
		if (version.newerThan(ProtocolVersion.v1_14)) {
			return !exception(version, neighbor) && faceSolid || pane;
		}
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_13)) {
			return !paneException13(neighbor) && faceSolid || pane;
		}
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_12)) {
			return !paneException12(neighbor) && faceSolid || pane;
		}
		boolean glass = neighbor.is(Blocks.GLASS) || neighbor.getBlock() instanceof StainedGlassBlock;
		if (version.newerThanOrEqualTo(ProtocolVersion.v1_9)) {
			return LegacyBlockProperties.fullCube(neighbor) || glass || pane;
		}
		return LegacyBlockProperties.opaqueCube(neighbor) || glass || pane;
	}

	private static boolean connectsAsSolid(BlockState state) {
		return LegacyBlockProperties.opaqueMaterial(state) && LegacyBlockProperties.fullCube(state) && !gourd(state);
	}

	private static boolean exception(ProtocolVersion version, BlockState state) {
		return exceptionWithoutShulker(state) || version.newerThanOrEqualTo(ProtocolVersion.v1_15) && state.getBlock() instanceof ShulkerBoxBlock;
	}

	private static boolean exceptionWithoutShulker(BlockState state) {
		Block block = state.getBlock();
		return block instanceof LeavesBlock
			|| block == Blocks.BARRIER
			|| block == Blocks.CARVED_PUMPKIN
			|| block == Blocks.JACK_O_LANTERN
			|| block == Blocks.MELON
			|| block == Blocks.PUMPKIN;
	}

	private static boolean fenceException12(BlockState state) {
		Block block = state.getBlock();
		return LegacyBlockProperties.refusesAttachment(block) || block == Blocks.BARRIER || block == Blocks.MELON || block == Blocks.PUMPKIN || block == Blocks.JACK_O_LANTERN;
	}

	private static boolean fenceException13(BlockState state) {
		Block block = state.getBlock();
		return LegacyBlockProperties.refusesAttachment(block)
			|| block instanceof ConduitBlock
			|| block == Blocks.BARRIER
			|| block == Blocks.MELON
			|| block == Blocks.PUMPKIN
			|| block == Blocks.CARVED_PUMPKIN
			|| block == Blocks.JACK_O_LANTERN
			|| block instanceof FrostedIceBlock
			|| block instanceof TntBlock;
	}

	private static boolean paneException12(BlockState state) {
		Block block = state.getBlock();
		return state.getBlock() instanceof ShulkerBoxBlock
			|| block instanceof LeavesBlock
			|| block instanceof BeaconBlock
			|| block instanceof AbstractCauldronBlock
			|| block == Blocks.GLOWSTONE
			|| block == Blocks.ICE
			|| block == Blocks.SEA_LANTERN
			|| block == Blocks.PISTON
			|| block == Blocks.STICKY_PISTON
			|| block == Blocks.PISTON_HEAD
			|| block == Blocks.MELON
			|| block == Blocks.PUMPKIN
			|| block == Blocks.JACK_O_LANTERN
			|| block == Blocks.BARRIER;
	}

	private static boolean paneException13(BlockState state) {
		return paneException12(state) || state.is(Blocks.CARVED_PUMPKIN);
	}

	private static boolean gourd(BlockState state) {
		Block block = state.getBlock();
		return block == Blocks.PUMPKIN || block == Blocks.JACK_O_LANTERN || block == Blocks.MELON;
	}
}
