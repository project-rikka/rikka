package sh.rikka.client.mods.hud.panel;

import net.minecraft.world.item.ItemStack;

public enum DurabilityText {
	OFF,
	VALUE,
	PERCENT;

	private static final int PERCENT_SCALE = 100;

	String label(ItemStack stack) {
		return stack.isDamageableItem() ? format(stack.getMaxDamage() - stack.getDamageValue(), stack.getMaxDamage()) : "";
	}

	String widestLabel(ItemStack stack) {
		return stack.isDamageableItem() ? format(stack.getMaxDamage(), stack.getMaxDamage()) : "";
	}

	private String format(int remaining, int maximum) {
		return switch (this) {
			case OFF -> "";
			case VALUE -> Integer.toString(remaining);
			case PERCENT -> Math.round((float) remaining * PERCENT_SCALE / maximum) + "%";
		};
	}
}
