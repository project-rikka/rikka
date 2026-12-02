package sh.rikka.client.mixin.fidelity.world;

import com.viaversion.viaversion.api.connection.UserConnection;
import com.viaversion.viaversion.protocols.v1_14_4to1_15.Protocol1_14_4To1_15;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.world.WolfHealthTracker;

@Mixin(value = Protocol1_14_4To1_15.class, remap = false)
abstract class WolfHealthTrackerRegistrationMixin {
	@Inject(method = "init", at = @At("RETURN"))
	private void rikka$registerWolfHealthTracker(UserConnection connection, CallbackInfo callback) {
		connection.put(new WolfHealthTracker());
	}
}
