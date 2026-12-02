package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.PositionMoveRotation;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(PositionMoveRotation.class)
abstract class PositionMoveRotationMixin {
	@WrapOperation(method = "calculateAbsolute", at = @At(value = "INVOKE", target = "Lnet/minecraft/util/Mth;clamp(FFF)F"))
	private static float rikka$unclampedTeleportPitch(float pitch, float min, float max, Operation<Float> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_4) ? pitch : original.call(pitch, min, max);
	}
}
