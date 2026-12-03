package sh.rikka.client.mods.counter;

import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

enum PotionForm {
	DRINKABLE(Items.POTION),
	SPLASH(Items.SPLASH_POTION),
	LINGERING(Items.LINGERING_POTION);

	private final Item item;

	PotionForm(Item item) {
		this.item = item;
	}

	Item item() {
		return this.item;
	}

	boolean matches(ItemStack stack) {
		return stack.is(this.item);
	}
}
