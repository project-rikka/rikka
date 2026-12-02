package sh.rikka.client.mixin.fidelity.world;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.animal.camel.CamelHusk;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(CamelHusk.class)
abstract class CamelHuskMixin {
	@Inject(method = "canBeABaby", at = @At("HEAD"), cancellable = true)
	private void rikka$allowBabyVariant(CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_11)) {
			callback.setReturnValue(true);
		}
	}
}
