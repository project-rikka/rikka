package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.item.FireChargeItem;
import net.minecraft.world.item.context.UseOnContext;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(FireChargeItem.class)
abstract class FireChargeItemMixin {
	@Inject(method = "useOn", at = @At("HEAD"), cancellable = true)
	private void rikka$igniteOnServer(UseOnContext context, CallbackInfoReturnable<InteractionResult> callback) {
		if (context.getLevel().isClientSide() && ServerVersion.atMost(ProtocolVersion.v1_14_4)) {
			callback.setReturnValue(InteractionResult.SUCCESS);
		}
	}
}
