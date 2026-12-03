package sh.rikka.client.render.gui;

import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import net.minecraft.world.inventory.tooltip.TooltipComponent;

public interface TooltipImage extends TooltipComponent {
	ClientTooltipComponent client();

	static ClientTooltipComponent client(TooltipComponent component) {
		return component instanceof TooltipImage image ? image.client() : ClientTooltipComponent.create(component);
	}
}
