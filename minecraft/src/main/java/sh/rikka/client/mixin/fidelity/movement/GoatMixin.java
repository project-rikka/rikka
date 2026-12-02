package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.entity.animal.goat.Goat;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.movement.LegacyBabyDimensions;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Goat.class)
abstract class GoatMixin extends Animal {
	protected GoatMixin(EntityType<? extends Animal> type, Level level) {
		super(type, level);
	}

	@Inject(method = "getDefaultDimensions", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyDimensions(Pose pose, CallbackInfoReturnable<EntityDimensions> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v26_1)) {
			callback.setReturnValue(pose == Pose.LONG_JUMPING ? LegacyBabyDimensions.GOAT_LONG_JUMP.scale(this.getAgeScale()) : super.getDefaultDimensions(pose));
		}
	}

	@WrapOperation(method = "getAgeScale", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/animal/goat/Goat;isBaby()Z"))
	private boolean rikka$legacyAgeScale(Goat goat, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_21_11) && original.call(goat);
	}
}
