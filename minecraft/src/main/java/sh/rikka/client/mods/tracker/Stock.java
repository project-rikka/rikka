package sh.rikka.client.mods.tracker;

import net.minecraft.world.item.ItemStack;

record Stock(String key, ItemStack icon, String name, int count) {
	Stock plus(int more) {
		return new Stock(this.key, this.icon, this.name, this.count + more);
	}
}
