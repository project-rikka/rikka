package sh.rikka.client.mixin.hook;

import net.minecraft.client.gui.screens.inventory.AbstractContainerScreen;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.render.gui.TooltipImage;

@Mixin(AbstractContainerScreen.class)
abstract class AbstractContainerScreenMixin {
	@Inject(method = "showTooltipWithItemInHand", at = @At("HEAD"), cancellable = true)
	private void rikka$tooltipImageWithItemInHand(ItemStack item, CallbackInfoReturnable<Boolean> callback) {
		callback.setReturnValue(item.getTooltipImage().map(TooltipImage::client).map(ClientTooltipComponent::showTooltipWithItemInHand).orElse(false));
	}
}
