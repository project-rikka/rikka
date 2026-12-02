package sh.rikka.client.fidelity.items;

import com.mojang.serialization.MapCodec;
import net.minecraft.core.component.DataComponents;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.world.item.DyeColor;
import net.minecraft.world.item.DyeItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.crafting.CraftingInput;
import net.minecraft.world.item.crafting.CustomRecipe;
import net.minecraft.world.item.crafting.RecipeSerializer;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.ShulkerBoxBlock;

final class ShulkerBoxColoringRecipe extends CustomRecipe {
	static final RecipeSerializer<ShulkerBoxColoringRecipe> SERIALIZER = new RecipeSerializer<>(
		MapCodec.unit(new ShulkerBoxColoringRecipe()),
		StreamCodec.unit(new ShulkerBoxColoringRecipe())
	);

	@Override
	public boolean matches(CraftingInput input, Level level) {
		int boxes = 0;
		int dyes = 0;
		for (int index = 0; index < input.size(); index++) {
			ItemStack stack = input.getItem(index);
			if (stack.isEmpty()) {
				continue;
			}
			if (Block.byItem(stack.getItem()) instanceof ShulkerBoxBlock) {
				boxes++;
			} else if (stack.getItem() instanceof DyeItem) {
				dyes++;
			} else {
				return false;
			}
			if (dyes > 1 || boxes > 1) {
				return false;
			}
		}
		return boxes == 1 && dyes == 1;
	}

	@Override
	public ItemStack assemble(CraftingInput input) {
		ItemStack result = ItemStack.EMPTY;
		ItemStack dyeStack = Items.DYE.white().getDefaultInstance();
		for (int index = 0; index < input.size(); index++) {
			ItemStack stack = input.getItem(index);
			if (stack.isEmpty()) {
				continue;
			}
			Item item = stack.getItem();
			if (Block.byItem(item) instanceof ShulkerBoxBlock) {
				result = stack;
			} else if (item instanceof DyeItem) {
				dyeStack = stack;
			}
		}
		DyeColor dye = dyeStack.get(DataComponents.DYE);
		return result.transmuteCopy(dye == null ? Blocks.SHULKER_BOX : Blocks.DYED_SHULKER_BOX.pick(dye), 1);
	}

	@Override
	public RecipeSerializer<ShulkerBoxColoringRecipe> getSerializer() {
		return SERIALIZER;
	}
}
