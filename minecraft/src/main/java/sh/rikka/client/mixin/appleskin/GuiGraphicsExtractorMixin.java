package sh.rikka.client.mixin.appleskin;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import net.minecraft.world.inventory.tooltip.TooltipComponent;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.mods.appleskin.AppleSkinHooks;

@Mixin(GuiGraphicsExtractor.class)
abstract class GuiGraphicsExtractorMixin {
	@WrapOperation(
		method = {"lambda$setTooltipForNextFrame$0", "lambda$setTooltipForNextFrame$1"},
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/gui/screens/inventory/tooltip/ClientTooltipComponent;create(Lnet/minecraft/world/inventory/tooltip/TooltipComponent;)Lnet/minecraft/client/gui/screens/inventory/tooltip/ClientTooltipComponent;"
		)
	)
	private static ClientTooltipComponent rikka$foodTooltip(TooltipComponent component, Operation<ClientTooltipComponent> original) {
		return AppleSkinHooks.tooltipComponent(component, vanilla -> original.call(vanilla));
	}
}
