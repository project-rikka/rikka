package sh.rikka.client.fidelity.combat;

import java.util.IdentityHashMap;
import java.util.Map;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import org.jspecify.annotations.Nullable;

public record LegacyTool(Kind kind, Tier tier) {
	private static final Map<Item, LegacyTool> TOOLS = tools();

	public static @Nullable LegacyTool of(ItemStack stack) {
		return TOOLS.get(stack.getItem());
	}

	public float speed() {
		return this.tier.speed;
	}

	public boolean reaches(Tier required) {
		return this.tier.level >= required.level;
	}

	private static Map<Item, LegacyTool> tools() {
		Map<Item, LegacyTool> tools = new IdentityHashMap<>();
		tier(tools, Tier.WOOD, Items.WOODEN_PICKAXE, Items.WOODEN_AXE, Items.WOODEN_SHOVEL, Items.WOODEN_HOE, Items.WOODEN_SWORD);
		tier(tools, Tier.STONE, Items.STONE_PICKAXE, Items.STONE_AXE, Items.STONE_SHOVEL, Items.STONE_HOE, Items.STONE_SWORD);
		tier(tools, Tier.IRON, Items.IRON_PICKAXE, Items.IRON_AXE, Items.IRON_SHOVEL, Items.IRON_HOE, Items.IRON_SWORD);
		tier(tools, Tier.DIAMOND, Items.DIAMOND_PICKAXE, Items.DIAMOND_AXE, Items.DIAMOND_SHOVEL, Items.DIAMOND_HOE, Items.DIAMOND_SWORD);
		tier(tools, Tier.GOLD, Items.GOLDEN_PICKAXE, Items.GOLDEN_AXE, Items.GOLDEN_SHOVEL, Items.GOLDEN_HOE, Items.GOLDEN_SWORD);
		tier(tools, Tier.NETHERITE, Items.NETHERITE_PICKAXE, Items.NETHERITE_AXE, Items.NETHERITE_SHOVEL, Items.NETHERITE_HOE, Items.NETHERITE_SWORD);
		tools.put(Items.SHEARS, new LegacyTool(Kind.SHEARS, Tier.NONE));
		return tools;
	}

	private static void tier(Map<Item, LegacyTool> tools, Tier tier, Item pickaxe, Item axe, Item shovel, Item hoe, Item sword) {
		tools.put(pickaxe, new LegacyTool(Kind.PICKAXE, tier));
		tools.put(axe, new LegacyTool(Kind.AXE, tier));
		tools.put(shovel, new LegacyTool(Kind.SHOVEL, tier));
		tools.put(hoe, new LegacyTool(Kind.HOE, tier));
		tools.put(sword, new LegacyTool(Kind.SWORD, tier));
	}

	public enum Kind {
		PICKAXE,
		AXE,
		SHOVEL,
		HOE,
		SWORD,
		SHEARS
	}

	public enum Tier {
		WOOD(0, 2.0F),
		STONE(1, 4.0F),
		IRON(2, 6.0F),
		DIAMOND(3, 8.0F),
		GOLD(0, 12.0F),
		NETHERITE(4, 9.0F),
		NONE(0, 1.0F);

		private final int level;
		private final float speed;

		Tier(int level, float speed) {
			this.level = level;
			this.speed = speed;
		}
	}
}
