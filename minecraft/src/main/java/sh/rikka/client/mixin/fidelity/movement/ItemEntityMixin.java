package sh.rikka.client.mixin.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.item.ItemEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ItemEntity.class)
abstract class ItemEntityMixin {
	@Inject(method = "setUnderwaterMovement", at = @At("HEAD"), cancellable = true)
	private void rikka$noLegacyItemBuoyancy(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			callback.cancel();
		}
	}
}
