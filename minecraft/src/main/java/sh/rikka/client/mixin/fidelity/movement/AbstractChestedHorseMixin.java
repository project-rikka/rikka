package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.animal.equine.AbstractChestedHorse;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.movement.LegacyBabyDimensions;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(AbstractChestedHorse.class)
abstract class AbstractChestedHorseMixin {
	@ModifyExpressionValue(
		method = "getDefaultDimensions",
		at = @At(
			value = "FIELD",
			target = "Lnet/minecraft/world/entity/animal/equine/AbstractChestedHorse;babyDimensions:Lnet/minecraft/world/entity/EntityDimensions;",
			opcode = Opcodes.GETFIELD
		)
	)
	private EntityDimensions rikka$legacyBabyDimensions(EntityDimensions dimensions) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_11)) {
			return LegacyBabyDimensions.oldChestedHorse(((Entity) (Object) this).getType());
		}
		return dimensions;
	}
}
