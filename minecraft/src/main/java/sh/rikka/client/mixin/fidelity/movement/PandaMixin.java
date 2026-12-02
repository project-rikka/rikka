package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.animal.panda.Panda;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.movement.LegacyBabyDimensions;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Panda.class)
abstract class PandaMixin {
	@ModifyExpressionValue(
		method = "getDefaultDimensions",
		at = @At(value = "FIELD", target = "Lnet/minecraft/world/entity/animal/panda/Panda;BABY_DIMENSIONS:Lnet/minecraft/world/entity/EntityDimensions;", opcode = Opcodes.GETSTATIC)
	)
	private EntityDimensions rikka$legacyBabyDimensions(EntityDimensions dimensions) {
		return ServerVersion.atMost(ProtocolVersion.v26_1) ? LegacyBabyDimensions.panda() : dimensions;
	}
}
