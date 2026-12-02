package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.animal.armadillo.Armadillo;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Armadillo.class)
abstract class ArmadilloMixin {
	@WrapOperation(method = "mobInteract", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/animal/armadillo/Armadillo;isScared()Z"))
	private boolean rikka$interactWhileRolledUp(Armadillo armadillo, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_20_5) && original.call(armadillo);
	}
}
