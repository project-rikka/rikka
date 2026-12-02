package sh.rikka.client.fidelity.combat;

import net.minecraft.world.level.block.AbstractBannerBlock;
import net.minecraft.world.level.block.AbstractCauldronBlock;
import net.minecraft.world.level.block.AbstractSkullBlock;
import net.minecraft.world.level.block.BedBlock;
import net.minecraft.world.level.block.BrewingStandBlock;
import net.minecraft.world.level.block.CakeBlock;
import net.minecraft.world.level.block.CocoaBlock;
import net.minecraft.world.level.block.CropBlock;
import net.minecraft.world.level.block.DoorBlock;
import net.minecraft.world.level.block.NetherWartBlock;
import net.minecraft.world.level.block.SignBlock;
import net.minecraft.world.level.block.StemBlock;
import net.minecraft.world.level.block.SugarCaneBlock;
import net.minecraft.world.level.block.BaseRailBlock;
import net.minecraft.world.level.block.BaseTorchBlock;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.ButtonBlock;
import net.minecraft.world.level.block.CandleBlock;
import net.minecraft.world.level.block.DiodeBlock;
import net.minecraft.world.level.block.EndRodBlock;
import net.minecraft.world.level.block.FlowerPotBlock;
import net.minecraft.world.level.block.LadderBlock;
import net.minecraft.world.level.block.LeavesBlock;
import net.minecraft.world.level.block.LeverBlock;
import net.minecraft.world.level.block.RedstoneWireBlock;
import net.minecraft.world.level.block.ScaffoldingBlock;
import net.minecraft.world.level.block.ShulkerBoxBlock;
import net.minecraft.world.level.block.StainedGlassBlock;
import net.minecraft.world.level.block.TrapDoorBlock;
import net.minecraft.world.level.block.TripWireBlock;
import net.minecraft.world.level.block.TripWireHookBlock;

public final class LegacyBlockClasses {
	private LegacyBlockClasses() {
	}

	public static boolean isDecoration(Block block) {
		return block instanceof BaseTorchBlock
			|| block instanceof ButtonBlock
			|| block instanceof LeverBlock
			|| block instanceof FlowerPotBlock
			|| block instanceof CandleBlock
			|| block instanceof AbstractSkullBlock
			|| block instanceof BaseRailBlock
			|| block instanceof EndRodBlock
			|| block instanceof DiodeBlock
			|| block instanceof RedstoneWireBlock
			|| block instanceof TripWireBlock
			|| block instanceof TripWireHookBlock
			|| block instanceof LadderBlock
			|| block instanceof ScaffoldingBlock;
	}

	public static boolean placedBySpecialItem(Block block) {
		return block instanceof DoorBlock
			|| block instanceof BedBlock
			|| block instanceof SignBlock
			|| block instanceof AbstractBannerBlock
			|| block instanceof AbstractSkullBlock
			|| block instanceof RedstoneWireBlock
			|| block instanceof SugarCaneBlock
			|| block instanceof CocoaBlock
			|| block instanceof CakeBlock
			|| block instanceof DiodeBlock
			|| block instanceof BrewingStandBlock
			|| block instanceof AbstractCauldronBlock
			|| block instanceof FlowerPotBlock
			|| block instanceof TripWireBlock
			|| block instanceof CropBlock
			|| block instanceof StemBlock
			|| block instanceof NetherWartBlock;
	}

	public static boolean refusesAttachment(Block block) {
		return block instanceof ShulkerBoxBlock
			|| block instanceof LeavesBlock
			|| block instanceof TrapDoorBlock
			|| block instanceof StainedGlassBlock
			|| block == Blocks.BEACON
			|| block == Blocks.CAULDRON
			|| block == Blocks.GLASS
			|| block == Blocks.GLOWSTONE
			|| block == Blocks.ICE
			|| block == Blocks.SEA_LANTERN
			|| block == Blocks.PISTON
			|| block == Blocks.STICKY_PISTON
			|| block == Blocks.PISTON_HEAD;
	}
}
