package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.projectile.ThrowableProjectile;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ThrowableProjectile.class)
abstract class ThrowableProjectileMixin {
	private static final int NEVER_NEW = Integer.MAX_VALUE;

	@ModifyExpressionValue(
		method = "shouldRenderAtSqrDistance",
		at = @At(value = "FIELD", target = "Lnet/minecraft/world/entity/projectile/ThrowableProjectile;tickCount:I")
	)
	private int rikka$visibleWhenNew(int tickCount) {
		return ServerVersion.atMost(ProtocolVersion.v1_15_2) ? NEVER_NEW : tickCount;
	}
}
