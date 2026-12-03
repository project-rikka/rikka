package sh.rikka.client.mods.counter;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import sh.rikka.client.core.setting.BoolSetting;
import sh.rikka.client.core.setting.RegistrySetSetting;
import sh.rikka.client.core.setting.ScreenPosition;
import sh.rikka.client.game.inventory.InventoryScan;

public final class ItemCounterMod extends CounterHudMod {
	private static final int SAMPLE_PEARLS = 8;
	private static final int SAMPLE_APPLES = 3;

	private final RegistrySetSetting<Item> items = registrySet("items", BuiltInRegistries.ITEM, List.of(Items.ENDER_PEARL, Items.GOLDEN_APPLE, Items.ARROW));
	private final BoolSetting armor = bool("armor", false);

	public ItemCounterMod(ScreenPosition defaultPosition) {
		super("item_counter", defaultPosition, "inventory_2");
	}

	@Override
	protected boolean countsArmor() {
		return this.armor.get();
	}

	@Override
	protected List<CounterRow> rows(List<ItemStack> stacks) {
		List<CounterRow> rows = new ArrayList<>();
		for (Identifier id : this.items.get()) {
			Item item = BuiltInRegistries.ITEM.getOptional(id).orElse(null);
			if (item == null) {
				continue;
			}
			rows.add(new CounterRow(id.toString(), new ItemStack(item), InventoryScan.count(stacks, item)));
		}
		return rows;
	}

	@Override
	protected List<CounterRow> samples() {
		return List.of(
			new CounterRow("sample:pearl", new ItemStack(Items.ENDER_PEARL), SAMPLE_PEARLS),
			new CounterRow("sample:apple", new ItemStack(Items.GOLDEN_APPLE), SAMPLE_APPLES)
		);
	}
}
