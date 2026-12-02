package sh.rikka.client.mixin.fidelity.items;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.inventory.MerchantMenu;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(MerchantMenu.class)
abstract class MerchantMenuMixin {
	@Inject(method = "tryMoveItems", at = @At("HEAD"), cancellable = true)
	private void rikka$leaveTradeSlotsToUser(int tradeIndex, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			callback.cancel();
		}
	}

	@Inject(method = "canTakeItemForPickAll", at = @At("HEAD"), cancellable = true)
	private void rikka$pickAllFromAnySlot(ItemStack carried, Slot target, CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			callback.setReturnValue(true);
		}
	}
}
