package sh.rikka.client.game.inventory;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;

public final class InventoryScan {
	private static final List<EquipmentSlot> ARMOR = List.of(EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS, EquipmentSlot.FEET);

	private InventoryScan() {
	}

	public static List<ItemStack> stacks(LocalPlayer player, boolean offhand, boolean armor, boolean carried) {
		List<ItemStack> stacks = new ArrayList<>(player.getInventory().getNonEquipmentItems());
		if (offhand) {
			stacks.add(player.getOffhandItem());
		}
		if (armor) {
			for (EquipmentSlot slot : ARMOR) {
				stacks.add(player.getItemBySlot(slot));
			}
		}
		if (carried) {
			stacks.add(player.containerMenu.getCarried());
		}
		return stacks;
	}

	public static int count(List<ItemStack> stacks, Item item) {
		int count = 0;
		for (ItemStack stack : stacks) {
			if (stack.is(item)) {
				count += stack.getCount();
			}
		}
		return count;
	}
}
