package sh.rikka.client.fidelity.collision;

import net.minecraft.world.level.block.AbstractCauldronBlock;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.LeavesBlock;
import net.minecraft.world.level.block.ShulkerBoxBlock;
import net.minecraft.world.level.block.StainedGlassBlock;
import net.minecraft.world.level.block.TrapDoorBlock;

public final class PistonAttachment {
	private PistonAttachment() {
	}

	public static boolean excludes(Block block) {
		return block instanceof ShulkerBoxBlock
			|| block instanceof LeavesBlock
			|| block instanceof TrapDoorBlock
			|| block instanceof StainedGlassBlock
			|| block instanceof AbstractCauldronBlock
			|| block == Blocks.BEACON
			|| block == Blocks.GLASS
			|| block == Blocks.GLOWSTONE
			|| block == Blocks.ICE
			|| block == Blocks.SEA_LANTERN
			|| block == Blocks.PISTON
			|| block == Blocks.STICKY_PISTON
			|| block == Blocks.PISTON_HEAD;
	}
}
