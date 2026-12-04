package sh.rikka.client.mixin.preview;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import java.util.Optional;
import java.util.function.Consumer;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.core.component.DataComponents;
import net.minecraft.network.chat.Component;
import net.minecraft.world.inventory.tooltip.TooltipComponent;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.TooltipFlag;
import net.minecraft.world.item.component.TooltipDisplay;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.mods.preview.PreviewHooks;

@Mixin(ItemStack.class)
abstract class ItemStackMixin {
	@ModifyReturnValue(method = "getTooltipImage", at = @At("RETURN"))
	private Optional<TooltipComponent> rikka$containerPreview(Optional<TooltipComponent> vanilla) {
		return PreviewHooks.tooltipImage((ItemStack) (Object) this, vanilla);
	}

	@WrapOperation(
		method = "addDetailsToTooltip",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/world/item/ItemStack;addToTooltip(Lnet/minecraft/core/component/DataComponentType;Lnet/minecraft/world/item/Item$TooltipContext;Lnet/minecraft/world/item/component/TooltipDisplay;Ljava/util/function/Consumer;Lnet/minecraft/world/item/TooltipFlag;)V"
		)
	)
	private void rikka$containerLines(
		ItemStack stack,
		DataComponentType<?> type,
		Item.TooltipContext context,
		TooltipDisplay display,
		Consumer<Component> lines,
		TooltipFlag flag,
		Operation<Void> original
	) {
		if (type != DataComponents.CONTAINER) {
			original.call(stack, type, context, display, lines, flag);
			return;
		}
		PreviewHooks.containerLines(stack, lines, () -> original.call(stack, type, context, display, lines, flag));
	}
}
