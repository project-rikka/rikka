package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.projectile.Projectile;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.combat.LegacyPick;

@Mixin(Projectile.class)
abstract class ProjectileMixin {
	@ModifyReturnValue(method = "getPickRadius", at = @At("RETURN"))
	private float rikka$collisionBorder(float radius) {
		return LegacyPick.collisionBorder((Entity) (Object) this, radius);
	}
}
