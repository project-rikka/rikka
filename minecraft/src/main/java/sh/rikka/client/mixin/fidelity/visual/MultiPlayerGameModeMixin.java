package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(MultiPlayerGameMode.class)
abstract class MultiPlayerGameModeMixin {
	private static final float DESTROY_STAGES = 10.0F;

	@Shadow
	private float destroyProgress;

	@Inject(method = "getDestroyStage", at = @At("HEAD"), cancellable = true)
	private void rikka$destroyStage(CallbackInfoReturnable<Integer> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_19_4)) {
			callback.setReturnValue((int) (this.destroyProgress * DESTROY_STAGES) - 1);
		}
	}
}
