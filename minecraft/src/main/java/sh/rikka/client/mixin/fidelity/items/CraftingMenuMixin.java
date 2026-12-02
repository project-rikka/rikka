package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.Container;
import net.minecraft.world.inventory.AbstractCraftingMenu;
import net.minecraft.world.inventory.CraftingMenu;
import net.minecraft.world.inventory.MenuType;
import net.minecraft.world.item.ItemStack;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.items.LegacyRecipes;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(CraftingMenu.class)
abstract class CraftingMenuMixin extends AbstractCraftingMenu {
	CraftingMenuMixin(@Nullable MenuType<?> type, int containerId, int width, int height) {
		super(type, containerId, width, height);
	}

	@Inject(method = "slotsChanged", at = @At("HEAD"))
	private void rikka$predictCraftingResult(Container container, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_11_1)) {
			LegacyRecipes.updateCraftingResult(this, this.craftSlots);
		}
	}

	@WrapOperation(method = "quickMoveStack", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/inventory/CraftingMenu;moveItemStackTo(Lnet/minecraft/world/item/ItemStack;IIZ)Z", ordinal = 1))
	private boolean rikka$noShiftClickIntoGrid(CraftingMenu menu, ItemStack stack, int start, int end, boolean fromLast, Operation<Boolean> original) {
		return !ServerVersion.atMost(ProtocolVersion.v1_14_4) && original.call(menu, stack, start, end, fromLast);
	}
}
