package sh.rikka.client.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.InfestedBlock;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyMining {
	private static final float FATIGUE_STEP_1_7 = 0.2F;
	private static final float FATIGUE_LEVEL_I = 0.3F;
	private static final float FATIGUE_LEVEL_II = 0.09F;
	private static final float FATIGUE_LEVEL_III = 0.0027F;
	private static final float FATIGUE_LEVEL_IV = 8.1E-4F;
	private static final float END_STONE_BRICKS_1_14 = 0.8F;
	private static final float PISTON_1_15 = 0.5F;
	private static final float INFESTED_1_12 = 0.75F;
	private static final float INFESTED_1_16 = 0.0F;

	private LegacyMining() {
	}

	public static boolean hasLegacyFatigue() {
		return ServerVersion.atMost(ProtocolVersion.v26_2);
	}

	public static float fatigueScale(int amplifier) {
		if (ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			return 1.0F - (amplifier + 1) * FATIGUE_STEP_1_7;
		}
		return switch (amplifier) {
			case 0 -> FATIGUE_LEVEL_I;
			case 1 -> FATIGUE_LEVEL_II;
			case 2 -> FATIGUE_LEVEL_III;
			default -> FATIGUE_LEVEL_IV;
		};
	}

	public static float hardness(Block block, float hardness) {
		if (block == Blocks.END_STONE_BRICKS || block == Blocks.END_STONE_BRICK_SLAB || block == Blocks.END_STONE_BRICK_STAIRS || block == Blocks.END_STONE_BRICK_WALL) {
			return ServerVersion.atMost(ProtocolVersion.v1_14_4) ? END_STONE_BRICKS_1_14 : hardness;
		}
		if (block == Blocks.PISTON || block == Blocks.STICKY_PISTON || block == Blocks.PISTON_HEAD) {
			return ServerVersion.atMost(ProtocolVersion.v1_15_2) ? PISTON_1_15 : hardness;
		}
		if (block instanceof InfestedBlock) {
			if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
				return INFESTED_1_12;
			}
			return ServerVersion.atMost(ProtocolVersion.v1_16_4) ? INFESTED_1_16 : hardness;
		}
		return hardness;
	}
}
