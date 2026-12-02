package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.legacy.bossbar.CommonBoss;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(CommonBoss.class)
abstract class CommonBossMixin {
	@WrapOperation(
		method = {"<init>", "setHealth"},
		at = @At(value = "INVOKE", target = "Lcom/google/common/base/Preconditions;checkArgument(ZLjava/lang/Object;)V")
	)
	private void rikka$unboundedHealth(boolean valid, Object message, Operation<Void> original) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_14_4)) {
			original.call(valid, message);
		}
	}
}
