package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.animal.feline.Cat;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Cat.class)
abstract class CatMixin {
	@WrapOperation(method = "getDefaultDimensions", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/animal/feline/Cat;isBaby()Z"))
	private boolean rikka$legacyAdultShape(Cat entity, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v26_1) && original.call(entity);
	}
}
