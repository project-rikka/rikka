package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import net.minecraft.world.entity.EntityDimensions;
import org.objectweb.asm.Opcodes;
import sh.rikka.client.fidelity.movement.LegacyBabyDimensions;
import net.minecraft.world.entity.monster.zombie.ZombieVillager;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ZombieVillager.class)
abstract class ZombieVillagerMixin {
	@WrapOperation(method = "getDefaultDimensions", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/monster/zombie/ZombieVillager;isBaby()Z"))
	private boolean rikka$legacyAdultShape(ZombieVillager entity, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_21_11) && original.call(entity);
	}

	@ModifyExpressionValue(
		method = "getDefaultDimensions",
		at = @At(value = "FIELD", target = "Lnet/minecraft/world/entity/monster/zombie/ZombieVillager;BABY_DIMENSIONS:Lnet/minecraft/world/entity/EntityDimensions;", opcode = Opcodes.GETSTATIC)
	)
	private EntityDimensions rikka$legacyBabyDimensions(EntityDimensions dimensions) {
		return ServerVersion.atMost(ProtocolVersion.v26_1) ? LegacyBabyDimensions.ZOMBIE_VILLAGER : dimensions;
	}
}
