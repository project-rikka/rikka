package sh.rikka.client.mods.counter;

import net.minecraft.world.item.ItemStack;
import sh.rikka.client.ui.hud.RowStack;

record CounterRow(String key, ItemStack icon, int count, String detail) implements RowStack.Keyed {
	CounterRow(String key, ItemStack icon, int count) {
		this(key, icon, count, "");
	}
}
