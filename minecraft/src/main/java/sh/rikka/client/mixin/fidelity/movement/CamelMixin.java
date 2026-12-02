package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.animal.camel.Camel;
import net.minecraft.world.entity.animal.equine.AbstractHorse;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.movement.LegacyCamelAnchor;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Camel.class)
abstract class CamelMixin extends AbstractHorse implements LegacyCamelAnchor {
	@Unique
	private static final float MAX_PASSENGER_YAW = 160.0F;
	@Unique
	private static final float LEGACY_BABY_SCALE = 0.45F;

	protected CamelMixin(EntityType<? extends AbstractHorse> type, Level level) {
		super(type, level);
	}

	@Shadow
	private double getBodyAnchorAnimationYOffset(boolean isFront, float partialTicks, EntityDimensions dimensions, float scale) {
		throw new AssertionError();
	}

	@Override
	public double rikka$bodyAnchorYOffset(boolean front, EntityDimensions dimensions, float scale) {
		return this.getBodyAnchorAnimationYOffset(front, 0.0F, dimensions, scale);
	}

	@Override
	public void onPassengerTurned(Entity passenger) {
		if (ServerVersion.atMost(ProtocolVersion.v1_20)) {
			if (this.getControllingPassenger() != passenger) {
				this.rikka$clampPassengerYaw(passenger);
			}
			return;
		}
		super.onPassengerTurned(passenger);
	}

	@Override
	protected void positionRider(Entity passenger, Entity.MoveFunction moveFunction) {
		super.positionRider(passenger, moveFunction);
		if (ServerVersion.atMost(ProtocolVersion.v1_20)) {
			this.rikka$clampPassengerYaw(passenger);
		}
	}

	@Inject(method = "getAgeScale", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyBabyScale(CallbackInfoReturnable<Float> callback) {
		if (this.isBaby() && ServerVersion.atMost(ProtocolVersion.v1_21_11)) {
			callback.setReturnValue(LEGACY_BABY_SCALE);
		}
	}

	@ModifyExpressionValue(method = "getBodyAnchorAnimationYOffset", at = @At(value = "CONSTANT", args = "doubleValue=0.375"))
	private double rikka$legacyScaledSitOffset(double offset, @Local(argsOnly = true, ordinal = 1) float scale) {
		return ServerVersion.atMost(ProtocolVersion.v26_1) ? offset * scale : offset;
	}

	@WrapOperation(method = {"getBodyAnchorAnimationYOffset", "getDefaultDimensions"}, at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/animal/camel/Camel;isBaby()Z"))
	private boolean rikka$legacyAdultShape(Camel camel, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v26_1) && original.call(camel);
	}

	@Unique
	private void rikka$clampPassengerYaw(Entity passenger) {
		passenger.setYBodyRot(this.getYRot());
		float passengerYaw = passenger.getYRot();
		float delta = Mth.wrapDegrees(passengerYaw - this.getYRot());
		float clamped = Mth.clamp(delta, -MAX_PASSENGER_YAW, MAX_PASSENGER_YAW);
		passenger.yRotO += clamped - delta;
		float yaw = passengerYaw + clamped - delta;
		passenger.setYRot(yaw);
		passenger.setYHeadRot(yaw);
	}
}
