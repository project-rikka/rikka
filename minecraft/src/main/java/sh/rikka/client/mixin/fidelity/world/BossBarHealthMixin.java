package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.minecraft.entitydata.EntityData;
import com.viaversion.viaversion.protocols.v1_8to1_9.storage.EntityTracker1_9;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Slice;

@Mixin(value = EntityTracker1_9.class, remap = false)
abstract class BossBarHealthMixin {
	private static final String ANTIFLICKER = "Lcom/viaversion/viaversion/api/configuration/ViaVersionConfig;isBossbarAntiflicker()Z";

	@WrapOperation(
		method = "handleEntityData",
		at = @At(value = "INVOKE", target = "Ljava/lang/Math;min(FF)F"),
		slice = @Slice(from = @At(value = "INVOKE", target = ANTIFLICKER))
	)
	private float rikka$keepUpperBound(float health, float limit, Operation<Float> original) {
		return health;
	}

	@WrapOperation(
		method = "handleEntityData",
		at = @At(value = "INVOKE", target = "Ljava/lang/Math;max(FF)F"),
		slice = @Slice(from = @At(value = "INVOKE", target = ANTIFLICKER))
	)
	private float rikka$keepLowerBound(float limit, float health, Operation<Float> original) {
		return health;
	}

	@WrapOperation(
		method = "handleEntityData",
		at = @At(value = "INVOKE", target = "Lcom/viaversion/viaversion/api/minecraft/entitydata/EntityData;getValue()Ljava/lang/Object;"),
		slice = @Slice(from = @At(value = "INVOKE", target = ANTIFLICKER))
	)
	private Object rikka$mapNotANumberToZero(EntityData data, Operation<Object> original) {
		Object value = original.call(data);
		return value instanceof Float health && health.isNaN() ? 0.0F : value;
	}
}
