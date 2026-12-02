package sh.rikka.client.mixin.fidelity.items;

import com.viaversion.viaversion.api.minecraft.item.Item;
import com.viaversion.viaversion.protocols.v1_8to1_9.rewriter.ItemPacketRewriter1_9;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.items.LegacyItemAttributes;

@Mixin(value = ItemPacketRewriter1_9.class, remap = false)
abstract class ItemPacketRewriter1_9Mixin {
	@Inject(method = "handleItemToClient", at = @At("RETURN"))
	private void rikka$attachLegacyAttributes(CallbackInfoReturnable<Item> callback) {
		Item item = callback.getReturnValue();
		if (item != null) {
			LegacyItemAttributes.attach(item);
		}
	}

	@Inject(method = "handleItemToServer", at = @At("RETURN"))
	private void rikka$detachLegacyAttributes(CallbackInfoReturnable<Item> callback) {
		Item item = callback.getReturnValue();
		if (item != null) {
			LegacyItemAttributes.detach(item);
		}
	}
}
