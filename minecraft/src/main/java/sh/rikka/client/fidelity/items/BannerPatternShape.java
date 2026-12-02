package sh.rikka.client.fidelity.items;

import net.minecraft.resources.ResourceKey;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.entity.BannerPattern;
import net.minecraft.world.level.block.entity.BannerPatterns;

enum BannerPatternShape {
	BASE(BannerPatterns.BASE),
	SQUARE_BOTTOM_LEFT(BannerPatterns.SQUARE_BOTTOM_LEFT, "   ", "   ", "#  "),
	SQUARE_BOTTOM_RIGHT(BannerPatterns.SQUARE_BOTTOM_RIGHT, "   ", "   ", "  #"),
	SQUARE_TOP_LEFT(BannerPatterns.SQUARE_TOP_LEFT, "#  ", "   ", "   "),
	SQUARE_TOP_RIGHT(BannerPatterns.SQUARE_TOP_RIGHT, "  #", "   ", "   "),
	STRIPE_BOTTOM(BannerPatterns.STRIPE_BOTTOM, "   ", "   ", "###"),
	STRIPE_TOP(BannerPatterns.STRIPE_TOP, "###", "   ", "   "),
	STRIPE_LEFT(BannerPatterns.STRIPE_LEFT, "#  ", "#  ", "#  "),
	STRIPE_RIGHT(BannerPatterns.STRIPE_RIGHT, "  #", "  #", "  #"),
	STRIPE_CENTER(BannerPatterns.STRIPE_CENTER, " # ", " # ", " # "),
	STRIPE_MIDDLE(BannerPatterns.STRIPE_MIDDLE, "   ", "###", "   "),
	STRIPE_DOWNRIGHT(BannerPatterns.STRIPE_DOWNRIGHT, "#  ", " # ", "  #"),
	STRIPE_DOWNLEFT(BannerPatterns.STRIPE_DOWNLEFT, "  #", " # ", "#  "),
	STRIPE_SMALL(BannerPatterns.STRIPE_SMALL, "# #", "# #", "   "),
	CROSS(BannerPatterns.CROSS, "# #", " # ", "# #"),
	STRAIGHT_CROSS(BannerPatterns.STRAIGHT_CROSS, " # ", "###", " # "),
	TRIANGLE_BOTTOM(BannerPatterns.TRIANGLE_BOTTOM, "   ", " # ", "# #"),
	TRIANGLE_TOP(BannerPatterns.TRIANGLE_TOP, "# #", " # ", "   "),
	TRIANGLES_BOTTOM(BannerPatterns.TRIANGLES_BOTTOM, "   ", "# #", " # "),
	TRIANGLES_TOP(BannerPatterns.TRIANGLES_TOP, " # ", "# #", "   "),
	DIAGONAL_LEFT(BannerPatterns.DIAGONAL_LEFT, "## ", "#  ", "   "),
	DIAGONAL_RIGHT(BannerPatterns.DIAGONAL_RIGHT_MIRROR, "   ", "  #", " ##"),
	DIAGONAL_LEFT_MIRROR(BannerPatterns.DIAGONAL_LEFT_MIRROR, "   ", "#  ", "## "),
	DIAGONAL_RIGHT_MIRROR(BannerPatterns.DIAGONAL_RIGHT, " ##", "  #", "   "),
	CIRCLE_MIDDLE(BannerPatterns.CIRCLE_MIDDLE, "   ", " # ", "   "),
	RHOMBUS_MIDDLE(BannerPatterns.RHOMBUS_MIDDLE, " # ", "# #", " # "),
	HALF_VERTICAL(BannerPatterns.HALF_VERTICAL, "## ", "## ", "## "),
	HALF_HORIZONTAL(BannerPatterns.HALF_HORIZONTAL, "###", "###", "   "),
	HALF_VERTICAL_MIRROR(BannerPatterns.HALF_VERTICAL_MIRROR, " ##", " ##", " ##"),
	HALF_HORIZONTAL_MIRROR(BannerPatterns.HALF_HORIZONTAL_MIRROR, "   ", "###", "###"),
	BORDER(BannerPatterns.BORDER, "###", "# #", "###"),
	CURLY_BORDER(BannerPatterns.CURLY_BORDER, new ItemStack(Blocks.VINE)),
	GRADIENT(BannerPatterns.GRADIENT, "# #", " # ", " # "),
	GRADIENT_UP(BannerPatterns.GRADIENT_UP, " # ", " # ", "# #"),
	BRICKS(BannerPatterns.BRICKS, new ItemStack(Blocks.BRICKS)),
	GLOBE(BannerPatterns.GLOBE),
	CREEPER(BannerPatterns.CREEPER, new ItemStack(Items.CREEPER_HEAD)),
	SKULL(BannerPatterns.SKULL, new ItemStack(Items.WITHER_SKELETON_SKULL)),
	FLOWER(BannerPatterns.FLOWER, new ItemStack(Blocks.OXEYE_DAISY)),
	MOJANG(BannerPatterns.MOJANG, new ItemStack(Items.ENCHANTED_GOLDEN_APPLE));

	private static final int RECIPE_ROWS = 3;

	private final ResourceKey<BannerPattern> pattern;
	private final String[] recipePattern = new String[RECIPE_ROWS];
	private ItemStack baseStack = ItemStack.EMPTY;

	BannerPatternShape(ResourceKey<BannerPattern> pattern) {
		this.pattern = pattern;
	}

	BannerPatternShape(ResourceKey<BannerPattern> pattern, ItemStack baseStack) {
		this(pattern);
		this.baseStack = baseStack;
	}

	BannerPatternShape(ResourceKey<BannerPattern> pattern, String first, String second, String third) {
		this(pattern);
		this.recipePattern[0] = first;
		this.recipePattern[1] = second;
		this.recipePattern[2] = third;
	}

	ResourceKey<BannerPattern> key() {
		return this.pattern;
	}

	boolean isCraftable() {
		return !this.baseStack.isEmpty() || this.recipePattern[0] != null;
	}

	boolean hasBaseStack() {
		return !this.baseStack.isEmpty();
	}

	ItemStack baseStack() {
		return this.baseStack;
	}

	String[] recipePattern() {
		return this.recipePattern;
	}
}
