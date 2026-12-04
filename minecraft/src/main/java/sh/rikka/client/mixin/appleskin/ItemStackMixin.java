package sh.rikka.client.mixin.appleskin;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import java.util.Optional;
import net.minecraft.world.inventory.tooltip.TooltipComponent;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.mods.appleskin.AppleSkinHooks;

@Mixin(ItemStack.class)
abstract class ItemStackMixin {
	@ModifyReturnValue(method = "getTooltipImage", at = @At("RETURN"))
	private Optional<TooltipComponent> rikka$foodTooltip(Optional<TooltipComponent> vanilla) {
		return AppleSkinHooks.tooltipImage((ItemStack) (Object) this, vanilla);
	}
}
