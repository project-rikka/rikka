package sh.rikka.client.mixin.fidelity.items;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.Container;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(targets = "net.minecraft.world.inventory.BrewingStandMenu$FuelSlot")
abstract class BrewingStandMenuFuelSlotMixin extends Slot {
	BrewingStandMenuFuelSlotMixin(Container container, int slot, int x, int y) {
		super(container, slot, x, y);
	}

	@Inject(method = "mayPlaceItem", at = @At("HEAD"), cancellable = true)
	private static void rikka$noFuelSlot(ItemStack stack, CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			callback.setReturnValue(false);
		}
	}

	@Override
	public boolean isActive() {
		return ServerVersion.newerThan(ProtocolVersion.v1_8);
	}
}
