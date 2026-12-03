package sh.rikka.client.mods.visual;

import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import org.jspecify.annotations.Nullable;

public enum PotionKind {
	DRINKABLE,
	SPLASH,
	LINGERING,
	TIPPED_ARROW;

	static @Nullable PotionKind of(ItemStack stack) {
		Item item = stack.getItem();
		if (item == Items.POTION) {
			return DRINKABLE;
		}
		if (item == Items.SPLASH_POTION) {
			return SPLASH;
		}
		if (item == Items.LINGERING_POTION) {
			return LINGERING;
		}
		return item == Items.TIPPED_ARROW ? TIPPED_ARROW : null;
	}
}
