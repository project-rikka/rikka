package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.animal.equine.AbstractHorse;
import net.minecraft.world.entity.animal.equine.SkeletonHorse;
import net.minecraft.world.level.Level;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.movement.LegacyBabyDimensions;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(SkeletonHorse.class)
abstract class SkeletonHorseMixin extends AbstractHorse {
	protected SkeletonHorseMixin(EntityType<? extends AbstractHorse> type, Level level) {
		super(type, level);
	}

	@Inject(method = "getWaterSlowDown", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyWaterSlowDown(CallbackInfoReturnable<Float> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			callback.setReturnValue(super.getWaterSlowDown());
		}
	}

	@ModifyExpressionValue(
		method = "getDefaultDimensions",
		at = @At(
			value = "FIELD",
			target = "Lnet/minecraft/world/entity/animal/equine/SkeletonHorse;BABY_DIMENSIONS:Lnet/minecraft/world/entity/EntityDimensions;",
			opcode = Opcodes.GETSTATIC
		)
	)
	private EntityDimensions rikka$legacyBabyDimensions(EntityDimensions dimensions) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_11) ? LegacyBabyDimensions.oldSkeletonHorse() : dimensions;
	}
}
