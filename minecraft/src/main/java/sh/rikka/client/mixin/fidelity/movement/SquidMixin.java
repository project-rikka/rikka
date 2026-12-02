package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.animal.squid.Squid;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Squid.class)
abstract class SquidMixin {
	@WrapOperation(method = "getDefaultDimensions", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/animal/squid/Squid;isBaby()Z"))
	private boolean rikka$legacyAdultShape(Squid entity, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_21_11) && original.call(entity);
	}
}
