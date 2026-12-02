package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.animal.equine.AbstractHorse;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.movement.LegacyHorseStance;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(AbstractHorse.class)
abstract class AbstractHorseMixin implements LegacyHorseStance {
	@Shadow
	private float standAnimO;

	@Override
	public float rikka$standAnimationO() {
		return this.standAnimO;
	}

	@WrapOperation(method = "addPassenger", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;absSnapRotationTo(FF)V"))
	private void rikka$noLegacyMountRotation(Entity passenger, float yRot, float xRot, Operation<Void> original) {
		if (ServerVersion.newerThan(ProtocolVersion.v1_21_7)) {
			original.call(passenger, yRot, xRot);
		}
	}
}
