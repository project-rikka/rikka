package sh.rikka.client.mods.tracker;

import net.minecraft.world.item.ItemStack;
import sh.rikka.client.ui.hud.RowStack;

final class Notice implements RowStack.Keyed {
	private final String key;
	private final ItemStack icon;
	private final String name;
	private int delta;
	private boolean rising;
	private long touchedTick;

	Notice(String key, ItemStack icon, String name, int delta, long tick) {
		this.key = key;
		this.icon = icon;
		this.name = name;
		this.delta = delta;
		this.rising = delta > 0;
		this.touchedTick = tick;
	}

	@Override
	public String key() {
		return this.key;
	}

	ItemStack icon() {
		return this.icon;
	}

	String name() {
		return this.name;
	}

	int delta() {
		return this.delta;
	}

	boolean rising() {
		return this.rising;
	}

	long touchedTick() {
		return this.touchedTick;
	}

	void merge(int change, long tick) {
		this.delta += change;
		this.rising = change > 0;
		this.touchedTick = tick;
	}
}
