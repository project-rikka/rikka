package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.function.Consumer;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.TooltipFlag;
import net.minecraft.world.item.component.TooltipDisplay;
import net.minecraft.world.item.component.TooltipProvider;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyVariable;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.items.AttributeTooltips;
import sh.rikka.client.fidelity.items.LegacyEnchantments;
import sh.rikka.client.fidelity.items.ViaItemTags;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ItemStack.class)
abstract class ItemStackMixin {
	@ModifyVariable(method = "addAttributeTooltips", at = @At("HEAD"), argsOnly = true)
	private Consumer<Component> rikka$withoutSlotHeaders(Consumer<Component> consumer) {
		return AttributeTooltips.withoutSlotHeaders(consumer);
	}

	@Inject(method = "addAttributeTooltips", at = @At("HEAD"))
	private void rikka$beginAttributeTooltips(Consumer<Component> consumer, TooltipDisplay display, @Nullable Player player, CallbackInfo callback) {
		AttributeTooltips.begin((ItemStack) (Object) this);
	}

	@Inject(method = "addAttributeTooltips", at = @At("RETURN"))
	private void rikka$endAttributeTooltips(Consumer<Component> consumer, TooltipDisplay display, @Nullable Player player, CallbackInfo callback) {
		AttributeTooltips.end();
	}

	@Inject(method = "addToTooltip(Lnet/minecraft/core/component/DataComponentType;Lnet/minecraft/world/item/component/TooltipProvider$Getter;Lnet/minecraft/world/item/Item$TooltipContext;Lnet/minecraft/world/item/component/TooltipDisplay;Ljava/util/function/Consumer;Lnet/minecraft/world/item/TooltipFlag;)V", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyEnchantmentTooltip(DataComponentType<?> type, TooltipProvider.Getter<?> getter, Item.TooltipContext context, TooltipDisplay display, Consumer<Component> consumer, TooltipFlag flag, CallbackInfo callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_20_3)) {
			return;
		}
		String name = LegacyEnchantments.tagName(type);
		if (name == null) {
			return;
		}
		CompoundTag tag = ViaItemTags.customData((ItemStack) (Object) this);
		if (tag == null) {
			return;
		}
		if (display.shows(type)) {
			LegacyEnchantments.appendTooltip(name, tag, context, consumer);
		}
		callback.cancel();
	}

	@WrapWithCondition(method = "addDetailsToTooltip", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/Item;appendHoverText(Lnet/minecraft/world/item/ItemStack;Lnet/minecraft/world/item/Item$TooltipContext;Lnet/minecraft/world/item/component/TooltipDisplay;Ljava/util/function/Consumer;Lnet/minecraft/world/item/TooltipFlag;)V"))
	private boolean rikka$keepAdditionalTooltip(Item item, ItemStack stack, Item.TooltipContext context, TooltipDisplay display, Consumer<Component> consumer, TooltipFlag flag) {
		return !ServerVersion.atMost(ProtocolVersion.v1_21_4) || !ViaItemTags.hidesAdditionalTooltip(stack);
	}
}
