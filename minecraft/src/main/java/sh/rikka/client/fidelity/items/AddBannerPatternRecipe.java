package sh.rikka.client.fidelity.items;

import com.mojang.serialization.MapCodec;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.Minecraft;
import net.minecraft.core.Holder;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.world.item.BannerItem;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.item.DyeItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.CraftingInput;
import net.minecraft.world.item.crafting.CustomRecipe;
import net.minecraft.world.item.crafting.RecipeSerializer;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.entity.BannerPattern;
import net.minecraft.world.level.block.entity.BannerPatternLayers;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ServerVersion;

final class AddBannerPatternRecipe extends CustomRecipe {
	static final RecipeSerializer<AddBannerPatternRecipe> SERIALIZER = new RecipeSerializer<>(
		MapCodec.unit(new AddBannerPatternRecipe()),
		StreamCodec.unit(new AddBannerPatternRecipe())
	);

	private static final int MAX_LAYERS = 6;
	private static final int GRID_WIDTH = 3;

	@Override
	public boolean matches(CraftingInput input, Level level) {
		boolean foundBanner = false;
		for (int index = 0; index < input.size(); index++) {
			ItemStack stack = input.getItem(index);
			if (stack.getItem() instanceof BannerItem) {
				if (foundBanner) {
					return false;
				}
				if (stack.getOrDefault(DataComponents.BANNER_PATTERNS, BannerPatternLayers.EMPTY).layers().size() >= MAX_LAYERS) {
					return false;
				}
				foundBanner = true;
			}
		}
		return foundBanner && findPattern(input) != null;
	}

	@Override
	public ItemStack assemble(CraftingInput input) {
		ItemStack result = ItemStack.EMPTY;
		for (int index = 0; index < input.size(); index++) {
			ItemStack stack = input.getItem(index);
			if (!stack.isEmpty() && stack.getItem() instanceof BannerItem) {
				result = stack.copy();
				result.setCount(1);
				break;
			}
		}
		BannerPatternShape shape = findPattern(input);
		if (shape == null) {
			return result;
		}
		Holder.Reference<BannerPattern> pattern = Minecraft.getInstance().getConnection().registryAccess()
			.lookupOrThrow(Registries.BANNER_PATTERN).getOrThrow(shape.key());
		DyeColor color = ServerVersion.atMost(ProtocolVersion.v1_12_2) ? DyeColor.BLACK : DyeColor.WHITE;
		for (int index = 0; index < input.size(); index++) {
			DyeColor dye = input.getItem(index).get(DataComponents.DYE);
			if (dye != null) {
				color = dye;
			}
		}
		BannerPatternLayers.Builder layers = new BannerPatternLayers.Builder();
		BannerPatternLayers existing = result.get(DataComponents.BANNER_PATTERNS);
		if (existing != null) {
			layers.addAll(existing);
		}
		layers.add(new BannerPatternLayers.Layer(pattern, color));
		result.set(DataComponents.BANNER_PATTERNS, layers.build());
		return result;
	}

	@Override
	public RecipeSerializer<AddBannerPatternRecipe> getSerializer() {
		return SERIALIZER;
	}

	private static @Nullable BannerPatternShape findPattern(CraftingInput input) {
		for (BannerPatternShape shape : BannerPatternShape.values()) {
			if (shape.isCraftable() && (shape.hasBaseStack() ? matchesBaseStack(input, shape) : matchesGrid(input, shape))) {
				return shape;
			}
		}
		return null;
	}

	private static boolean matchesBaseStack(CraftingInput input, BannerPatternShape shape) {
		boolean foundBase = false;
		boolean foundDye = false;
		for (int index = 0; index < input.size(); index++) {
			ItemStack stack = input.getItem(index);
			if (stack.isEmpty() || stack.getItem() instanceof BannerItem) {
				continue;
			}
			if (stack.getItem() instanceof DyeItem) {
				if (foundDye) {
					return false;
				}
				foundDye = true;
			} else {
				if (foundBase || !ItemStack.isSameItem(stack, shape.baseStack())) {
					return false;
				}
				foundBase = true;
			}
		}
		return foundBase && (foundDye || ServerVersion.atMost(ProtocolVersion.v1_10));
	}

	private static boolean matchesGrid(CraftingInput input, BannerPatternShape shape) {
		String[] rows = shape.recipePattern();
		if (input.size() != rows.length * rows[0].length()) {
			return false;
		}
		DyeColor patternColor = null;
		for (int index = 0; index < input.size(); index++) {
			ItemStack stack = input.getItem(index);
			Item item = stack.getItem();
			char cell = rows[index / GRID_WIDTH].charAt(index % GRID_WIDTH);
			if (!stack.isEmpty() && !(item instanceof BannerItem)) {
				DyeColor color = stack.get(DataComponents.DYE);
				if (color == null || patternColor != null && color != patternColor || cell == ' ') {
					return false;
				}
				patternColor = color;
			} else if (cell != ' ') {
				return false;
			}
		}
		return true;
	}
}
