package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.component.DataComponents;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.BrewingStandMenu;
import net.minecraft.world.inventory.MenuType;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.PotionIngredient;
import net.minecraft.world.item.crafting.RecipeAccess;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.items.BrewingStandLayout;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BrewingStandMenu.class)
abstract class BrewingStandMenuMixin extends AbstractContainerMenu {

	@Shadow
	@Final
	private Slot ingredientSlot;

	BrewingStandMenuMixin(@Nullable MenuType<?> type, int containerId) {
		super(type, containerId);
	}

	@Inject(method = "quickMoveStack", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyQuickMove(Player player, int slotIndex, CallbackInfoReturnable<ItemStack> callback) {
		ProtocolVersion version = ServerVersion.current();
		if (version.newerThan(ProtocolVersion.v1_14_4) || slotIndex < BrewingStandLayout.BREWING_SLOTS) {
			return;
		}
		Slot slot = this.slots.get(slotIndex);
		if (!slot.hasItem()) {
			return;
		}
		ItemStack stack = slot.getItem();
		ItemStack clicked = stack.copy();
		if (!this.rikka$moveLegacy(version, player, slotIndex, stack, clicked)) {
			callback.setReturnValue(ItemStack.EMPTY);
			return;
		}
		if (stack.isEmpty()) {
			slot.setByPlayer(ItemStack.EMPTY);
		} else {
			slot.setChanged();
		}
		if (stack.getCount() == clicked.getCount()) {
			callback.setReturnValue(ItemStack.EMPTY);
			return;
		}
		slot.onTake(player, clicked);
		callback.setReturnValue(clicked);
	}

	@WrapOperation(method = "quickMoveStack", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/crafting/PotionIngredient;isPotionInput(Lnet/minecraft/world/item/ItemStack;Lnet/minecraft/world/item/crafting/RecipeAccess;)Z"))
	private boolean rikka$singlePotionOnly(ItemStack stack, RecipeAccess recipes, Operation<Boolean> original) {
		return original.call(stack, recipes) && rikka$allowsPotionStack(ServerVersion.current(), stack);
	}

	private boolean rikka$moveLegacy(ProtocolVersion version, Player player, int slotIndex, ItemStack stack, ItemStack clicked) {
		boolean ingredient = version.olderThanOrEqualTo(ProtocolVersion.v1_10)
			? !this.ingredientSlot.hasItem() && this.ingredientSlot.mayPlace(stack)
			: this.ingredientSlot.mayPlace(stack);
		if (ingredient) {
			return this.moveItemStackTo(stack, BrewingStandLayout.INGREDIENT_SLOT, BrewingStandLayout.FUEL_SLOT, false);
		}
		if (PotionIngredient.isPotionInput(clicked, player.level().recipeAccess()) && rikka$allowsPotionStack(version, clicked)) {
			return this.moveItemStackTo(stack, BrewingStandLayout.BOTTLES_START, BrewingStandLayout.BOTTLES_END, false);
		}
		if (version.newerThan(ProtocolVersion.v1_8) && clicked.has(DataComponents.BREWING_FUEL)) {
			return this.moveItemStackTo(stack, BrewingStandLayout.FUEL_SLOT, BrewingStandLayout.BREWING_SLOTS, false);
		}
		if (slotIndex < BrewingStandLayout.INVENTORY_END) {
			return this.moveItemStackTo(stack, BrewingStandLayout.INVENTORY_END, BrewingStandLayout.HOTBAR_END, false);
		}
		return this.moveItemStackTo(stack, BrewingStandLayout.BREWING_SLOTS, BrewingStandLayout.INVENTORY_END, false);
	}

	private static boolean rikka$allowsPotionStack(ProtocolVersion version, ItemStack stack) {
		return !version.betweenInclusive(ProtocolVersion.v1_12, ProtocolVersion.v1_20_3) || stack.getCount() == 1;
	}
}
