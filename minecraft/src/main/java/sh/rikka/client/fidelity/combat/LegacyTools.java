package sh.rikka.client.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.EnumSet;
import java.util.HashSet;
import java.util.Set;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.ShulkerBoxBlock;
import net.minecraft.world.level.block.state.BlockState;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyTools {
	private static final float BARE_HAND = 1.0F;
	private static final float SWORD_ON_COBWEB = 15.0F;
	private static final float SWORD_ON_PLANTS = 1.5F;
	private static final float SHEARS_ON_LEAVES = 15.0F;
	private static final float SHEARS_ON_WOOL = 5.0F;
	private static final int DIAMOND_LEVEL = 3;
	private static final int IRON_LEVEL = 2;
	private static final int STONE_LEVEL = 1;

	private static final Set<Block> RAILS = blocks(Blocks.RAIL, Blocks.POWERED_RAIL, Blocks.DETECTOR_RAIL, Blocks.ACTIVATOR_RAIL);
	private static final Set<Block> SHULKER_BOXES = union(blocks(Blocks.SHULKER_BOX), Set.copyOf(Blocks.DYED_SHULKER_BOX.asList()));
	private static final Set<Block> WOODEN_BUTTONS_1_13 = blocks(
		Blocks.OAK_BUTTON, Blocks.SPRUCE_BUTTON, Blocks.BIRCH_BUTTON, Blocks.JUNGLE_BUTTON, Blocks.ACACIA_BUTTON, Blocks.DARK_OAK_BUTTON
	);
	private static final Set<Block> PUMPKINS_AND_MELON = blocks(Blocks.PUMPKIN, Blocks.CARVED_PUMPKIN, Blocks.JACK_O_LANTERN, Blocks.MELON);
	private static final Set<Block> CONCRETE_POWDERS = Set.copyOf(Blocks.CONCRETE_POWDER.asList());
	private static final Set<Block> WOOL = Set.copyOf(Blocks.WOOL.asList());
	private static final Set<Block> SHOVEL_1_7 = blocks(
		Blocks.CLAY, Blocks.DIRT, Blocks.COARSE_DIRT, Blocks.PODZOL, Blocks.FARMLAND, Blocks.GRASS_BLOCK, Blocks.GRAVEL, Blocks.MYCELIUM,
		Blocks.SAND, Blocks.RED_SAND, Blocks.SNOW, Blocks.SNOW_BLOCK, Blocks.SOUL_SAND
	);
	private static final Set<Block> SHOVEL_1_9 = union(SHOVEL_1_7, CONCRETE_POWDERS, blocks(Blocks.DIRT_PATH));
	private static final Set<Block> SHOVEL_1_16 = union(SHOVEL_1_9, blocks(Blocks.SOUL_SOIL));
	private static final Set<Block> HOE_1_16 = blocks(
		Blocks.NETHER_WART_BLOCK, Blocks.WARPED_WART_BLOCK, Blocks.HAY_BLOCK, Blocks.DRIED_KELP_BLOCK, Blocks.TARGET, Blocks.SHROOMLIGHT,
		Blocks.SPONGE, Blocks.WET_SPONGE, Blocks.OAK_LEAVES, Blocks.SPRUCE_LEAVES, Blocks.BIRCH_LEAVES, Blocks.JUNGLE_LEAVES,
		Blocks.ACACIA_LEAVES, Blocks.DARK_OAK_LEAVES
	);
	private static final Set<Block> NEEDS_DIAMOND = blocks(
		Blocks.OBSIDIAN, Blocks.CRYING_OBSIDIAN, Blocks.NETHERITE_BLOCK, Blocks.RESPAWN_ANCHOR, Blocks.ANCIENT_DEBRIS
	);
	private static final Set<Block> NEEDS_IRON = blocks(
		Blocks.DIAMOND_BLOCK, Blocks.DIAMOND_ORE, Blocks.EMERALD_ORE, Blocks.EMERALD_BLOCK, Blocks.GOLD_BLOCK, Blocks.GOLD_ORE, Blocks.REDSTONE_ORE
	);
	private static final Set<Block> NEEDS_STONE = blocks(Blocks.IRON_BLOCK, Blocks.IRON_ORE, Blocks.LAPIS_BLOCK, Blocks.LAPIS_ORE);
	private static final Set<Block> TOOL_ONLY_DROPS = blocks(Blocks.SNOW, Blocks.SNOW_BLOCK, Blocks.COBWEB);
	private static final Set<Block> SHOVEL_DROPS = blocks(Blocks.SNOW, Blocks.SNOW_BLOCK);
	private static final Set<Block> SHEARS_DROPS = blocks(Blocks.COBWEB, Blocks.REDSTONE_WIRE, Blocks.TRIPWIRE);
	private static final Set<Block> SWORD_INSTANT = blocks(Blocks.BAMBOO, Blocks.BAMBOO_SAPLING);
	private static final Set<LegacyMaterial> SWORD_MATERIALS = EnumSet.of(
		LegacyMaterial.PLANT, LegacyMaterial.REPLACEABLE_PLANT, LegacyMaterial.LEAVES, LegacyMaterial.VEGETABLE
	);

	private LegacyTools() {
	}

	public static boolean applies() {
		return ServerVersion.atMost(ProtocolVersion.v1_16_4);
	}

	public static float destroySpeed(ItemStack stack, BlockState state) {
		LegacyTool tool = LegacyTool.of(stack);
		if (tool == null) {
			return BARE_HAND;
		}
		Era era = Era.current();
		Block block = state.getBlock();
		LegacyMaterial material = material(block);
		return switch (tool.kind()) {
			case PICKAXE -> material == LegacyMaterial.MINERAL || era.pickaxeExtras.contains(block) ? tool.speed() : BARE_HAND;
			case AXE -> era.axeMaterials.contains(material) || era.axeExtras.contains(block) ? tool.speed() : BARE_HAND;
			case SHOVEL -> era.shovel.contains(block) ? tool.speed() : BARE_HAND;
			case HOE -> era.hoe.contains(block) ? tool.speed() : BARE_HAND;
			case SWORD -> swordSpeed(block, material);
			case SHEARS -> shearsSpeed(block, material);
		};
	}

	public static boolean requiresTool(BlockState state) {
		Block block = state.getBlock();
		return material(block) == LegacyMaterial.MINERAL || TOOL_ONLY_DROPS.contains(block);
	}

	public static boolean isCorrectTool(ItemStack stack, BlockState state) {
		LegacyTool tool = LegacyTool.of(stack);
		if (tool == null) {
			return false;
		}
		Block block = state.getBlock();
		return switch (tool.kind()) {
			case PICKAXE -> pickaxeHarvests(tool, block);
			case SHOVEL -> SHOVEL_DROPS.contains(block);
			case SWORD -> block == Blocks.COBWEB;
			case SHEARS -> SHEARS_DROPS.contains(block);
			case AXE, HOE -> false;
		};
	}

	public static boolean minesInstantly(ItemStack stack, BlockState state) {
		LegacyTool tool = LegacyTool.of(stack);
		return tool != null && tool.kind() == LegacyTool.Kind.SWORD && SWORD_INSTANT.contains(state.getBlock());
	}

	private static boolean pickaxeHarvests(LegacyTool tool, Block block) {
		if (NEEDS_DIAMOND.contains(block)) {
			return tool.reaches(DIAMOND_LEVEL);
		}
		if (NEEDS_IRON.contains(block)) {
			return tool.reaches(IRON_LEVEL);
		}
		if (NEEDS_STONE.contains(block)) {
			return tool.reaches(STONE_LEVEL);
		}
		return material(block) == LegacyMaterial.MINERAL;
	}

	private static float swordSpeed(Block block, @Nullable LegacyMaterial material) {
		if (block == Blocks.COBWEB) {
			return SWORD_ON_COBWEB;
		}
		return SWORD_MATERIALS.contains(material) ? SWORD_ON_PLANTS : BARE_HAND;
	}

	private static float shearsSpeed(Block block, @Nullable LegacyMaterial material) {
		if (block == Blocks.COBWEB || material == LegacyMaterial.LEAVES) {
			return SHEARS_ON_LEAVES;
		}
		return WOOL.contains(block) ? SHEARS_ON_WOOL : BARE_HAND;
	}

	private static @Nullable LegacyMaterial material(Block block) {
		if (block instanceof ShulkerBoxBlock && ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return LegacyMaterial.MINERAL;
		}
		return LegacyMaterial.of(block);
	}

	private static Set<Block> blocks(Block... blocks) {
		return Set.of(blocks);
	}

	@SafeVarargs
	private static Set<Block> union(Set<Block>... sets) {
		Set<Block> union = new HashSet<>();
		for (Set<Block> set : sets) {
			union.addAll(set);
		}
		return Set.copyOf(union);
	}

	private enum Era {
		RELEASE_1_7(
			union(RAILS, blocks(Blocks.ICE)),
			EnumSet.of(LegacyMaterial.WOOD, LegacyMaterial.PLANT, LegacyMaterial.REPLACEABLE_PLANT),
			blocks(Blocks.CARVED_PUMPKIN, Blocks.JACK_O_LANTERN),
			SHOVEL_1_7,
			Set.of()
		),
		RELEASE_1_8(
			union(RAILS, blocks(Blocks.ICE, Blocks.PACKED_ICE)),
			EnumSet.of(LegacyMaterial.WOOD, LegacyMaterial.PLANT, LegacyMaterial.REPLACEABLE_PLANT),
			blocks(Blocks.CARVED_PUMPKIN, Blocks.JACK_O_LANTERN, Blocks.MELON, Blocks.LADDER),
			SHOVEL_1_7,
			Set.of()
		),
		RELEASE_1_9(
			union(RAILS, blocks(Blocks.ICE, Blocks.PACKED_ICE, Blocks.STONE_BUTTON)),
			EnumSet.of(LegacyMaterial.WOOD, LegacyMaterial.PLANT, LegacyMaterial.REPLACEABLE_PLANT),
			blocks(Blocks.CARVED_PUMPKIN, Blocks.JACK_O_LANTERN, Blocks.MELON, Blocks.LADDER, Blocks.OAK_BUTTON),
			SHOVEL_1_9,
			Set.of()
		),
		RELEASE_1_13(
			union(RAILS, blocks(Blocks.ICE, Blocks.PACKED_ICE, Blocks.BLUE_ICE, Blocks.STONE_BUTTON)),
			EnumSet.of(LegacyMaterial.WOOD, LegacyMaterial.PLANT, LegacyMaterial.REPLACEABLE_PLANT),
			union(PUMPKINS_AND_MELON, WOODEN_BUTTONS_1_13, blocks(Blocks.LADDER)),
			SHOVEL_1_9,
			Set.of()
		),
		RELEASE_1_14(
			union(RAILS, SHULKER_BOXES, blocks(Blocks.ICE, Blocks.PACKED_ICE, Blocks.BLUE_ICE, Blocks.STONE_BUTTON)),
			EnumSet.of(LegacyMaterial.WOOD, LegacyMaterial.PLANT, LegacyMaterial.REPLACEABLE_PLANT, LegacyMaterial.BAMBOO),
			union(PUMPKINS_AND_MELON, WOODEN_BUTTONS_1_13, blocks(Blocks.LADDER, Blocks.SCAFFOLDING)),
			SHOVEL_1_9,
			Set.of()
		),
		RELEASE_1_16(
			union(RAILS, SHULKER_BOXES, blocks(Blocks.ICE, Blocks.PACKED_ICE, Blocks.BLUE_ICE, Blocks.STONE_BUTTON, Blocks.PISTON, Blocks.STICKY_PISTON, Blocks.PISTON_HEAD)),
			EnumSet.of(
				LegacyMaterial.WOOD, LegacyMaterial.NETHER_WOOD, LegacyMaterial.PLANT, LegacyMaterial.REPLACEABLE_PLANT, LegacyMaterial.BAMBOO,
				LegacyMaterial.VEGETABLE
			),
			union(WOODEN_BUTTONS_1_13, blocks(Blocks.CRIMSON_BUTTON, Blocks.WARPED_BUTTON, Blocks.LADDER, Blocks.SCAFFOLDING)),
			SHOVEL_1_16,
			HOE_1_16
		);

		private final Set<Block> pickaxeExtras;
		private final Set<LegacyMaterial> axeMaterials;
		private final Set<Block> axeExtras;
		private final Set<Block> shovel;
		private final Set<Block> hoe;

		Era(Set<Block> pickaxeExtras, Set<LegacyMaterial> axeMaterials, Set<Block> axeExtras, Set<Block> shovel, Set<Block> hoe) {
			this.pickaxeExtras = pickaxeExtras;
			this.axeMaterials = axeMaterials;
			this.axeExtras = axeExtras;
			this.shovel = shovel;
			this.hoe = hoe;
		}

		private static Era current() {
			if (ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
				return RELEASE_1_7;
			}
			if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
				return RELEASE_1_8;
			}
			if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
				return RELEASE_1_9;
			}
			if (ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
				return RELEASE_1_13;
			}
			if (ServerVersion.atMost(ProtocolVersion.v1_15_2)) {
				return RELEASE_1_14;
			}
			return RELEASE_1_16;
		}
	}
}
