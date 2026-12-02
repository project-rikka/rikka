package sh.rikka.client.mixin.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.item.BoneMealItem;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BoneMealItem.class)
abstract class BoneMealItemMixin {
	@Inject(method = "useOn", at = @At(value = "RETURN", ordinal = 1), cancellable = true)
	private void rikka$noSwingOnPredictedGrowth(CallbackInfoReturnable<InteractionResult> callback) {
		if (ServerVersion.current() == ProtocolVersion.v26_1) {
			callback.setReturnValue(InteractionResult.PASS);
		}
	}
}
