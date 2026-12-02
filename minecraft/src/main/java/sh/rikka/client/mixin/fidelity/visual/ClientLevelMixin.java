package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.multiplayer.ClientLevel;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ClientLevel.class)
abstract class ClientLevelMixin {
	private static final double PARTICLE_DISTANCE_SCALE = 4.0;

	@ModifyExpressionValue(
		method = "doAddParticle",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/phys/Vec3;distanceToSqr(DDD)D")
	)
	private double rikka$particleDistance(double distanceSquared) {
		return ServerVersion.atMost(ProtocolVersion.v1_8) ? distanceSquared * PARTICLE_DISTANCE_SCALE : distanceSquared;
	}
}
