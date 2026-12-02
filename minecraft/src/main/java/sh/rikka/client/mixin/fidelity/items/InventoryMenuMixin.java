package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.Container;
import net.minecraft.world.inventory.AbstractCraftingMenu;
import net.minecraft.world.inventory.InventoryMenu;
import net.minecraft.world.inventory.MenuType;
import net.minecraft.world.inventory.Slot;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.items.LegacyRecipes;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(InventoryMenu.class)
abstract class InventoryMenuMixin extends AbstractCraftingMenu {
	InventoryMenuMixin(@Nullable MenuType<?> type, int containerId, int width, int height) {
		super(type, containerId, width, height);
	}

	@WrapOperation(method = "<init>", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/inventory/InventoryMenu;addSlot(Lnet/minecraft/world/inventory/Slot;)Lnet/minecraft/world/inventory/Slot;", ordinal = 1))
	private Slot rikka$withoutOffhandSlot(InventoryMenu menu, Slot slot, Operation<Slot> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_8) ? slot : original.call(menu, slot);
	}

	@Inject(method = "slotsChanged", at = @At("HEAD"))
	private void rikka$predictCraftingResult(Container container, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_11_1)) {
			LegacyRecipes.updateCraftingResult(this, this.craftSlots);
		}
	}
}
