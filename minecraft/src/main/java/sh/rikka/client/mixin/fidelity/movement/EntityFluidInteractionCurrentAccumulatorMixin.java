package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.phys.Vec3;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(targets = "net.minecraft.world.entity.EntityFluidInteraction$CurrentAccumulator")
abstract class EntityFluidInteractionCurrentAccumulatorMixin {
	@WrapOperation(method = "applyTo", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/phys/Vec3;scale(D)Lnet/minecraft/world/phys/Vec3;", ordinal = 0))
	private Vec3 rikka$legacyNormalizedPlayerCurrent(Vec3 current, double scale, Operation<Vec3> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2) ? current.normalize() : original.call(current, scale);
	}

	@WrapOperation(method = "applyTo", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/phys/Vec3;length()D"))
	private double rikka$noLegacyMinimumCurrent(Vec3 impulse, Operation<Double> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_15_2) ? Double.MAX_VALUE : original.call(impulse);
	}

	@WrapOperation(method = "applyTo", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/phys/Vec3;lengthSqr()D"))
	private double rikka$legacyCurrentLength(Vec3 current, Operation<Double> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_11) ? current.length() : original.call(current);
	}

	@ModifyExpressionValue(method = "applyTo", at = @At(value = "CONSTANT", args = "doubleValue=9.999999747378752E-6"))
	private double rikka$noLegacyCurrentThreshold(double threshold) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_11) ? 0.0 : threshold;
	}
}
