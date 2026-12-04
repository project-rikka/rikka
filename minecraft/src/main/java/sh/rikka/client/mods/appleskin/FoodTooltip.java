package sh.rikka.client.mods.appleskin;

import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import sh.rikka.client.render.gui.TooltipImage;

record FoodTooltip(FoodValues food) implements TooltipImage {
	@Override
	public ClientTooltipComponent client() {
		return new FoodTooltipComponent(this);
	}
}
