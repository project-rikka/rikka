package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.animal.Animal;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Animal.class)
abstract class AnimalMixin {
	@ModifyExpressionValue(method = "mobInteract", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/Level;isClientSide()Z"))
	private boolean rikka$feedingFallsThrough(boolean clientSide) {
		return clientSide && ServerVersion.atLeast(ProtocolVersion.v1_15);
	}

	@ModifyExpressionValue(method = "mobInteract", at = @At(value = "FIELD", target = "Lnet/minecraft/world/InteractionResult;SUCCESS_SERVER:Lnet/minecraft/world/InteractionResult$Success;", opcode = Opcodes.GETSTATIC))
	private InteractionResult.Success rikka$swingWhenBreeding(InteractionResult.Success result) {
		return ServerVersion.atMost(ProtocolVersion.v1_21) ? InteractionResult.SUCCESS : result;
	}
}
