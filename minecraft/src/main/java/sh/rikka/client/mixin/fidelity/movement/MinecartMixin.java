package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.vehicle.minecart.Minecart;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Minecart.class)
abstract class MinecartMixin {
	@ModifyExpressionValue(
		method = "interact",
		at = @At(value = "FIELD", target = "Lnet/minecraft/world/InteractionResult;CONSUME:Lnet/minecraft/world/InteractionResult$Success;", opcode = Opcodes.GETSTATIC)
	)
	private InteractionResult.Success rikka$legacyBoardingSwing(InteractionResult.Success result) {
		return ServerVersion.atMost(ProtocolVersion.v26_2) ? InteractionResult.SUCCESS : result;
	}
}
