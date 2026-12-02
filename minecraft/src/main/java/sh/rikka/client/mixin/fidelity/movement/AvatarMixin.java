package sh.rikka.client.mixin.fidelity.movement;

import net.minecraft.world.entity.Avatar;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.Pose;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.movement.LegacyPlayerDimensions;

@Mixin(Avatar.class)
abstract class AvatarMixin {
	@Inject(method = "getDefaultDimensions", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyCrouchingDimensions(Pose pose, CallbackInfoReturnable<EntityDimensions> callback) {
		if (pose != Pose.CROUCHING) {
			return;
		}
		EntityDimensions legacy = LegacyPlayerDimensions.crouching();
		if (legacy != null) {
			callback.setReturnValue(legacy);
		}
	}
}
