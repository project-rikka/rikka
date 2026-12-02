package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.damagesource.DamageSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.decoration.ItemFrame;
import net.minecraft.world.entity.projectile.hurtingprojectile.AbstractHurtingProjectile;
import net.minecraft.world.entity.projectile.hurtingprojectile.DragonFireball;
import net.minecraft.world.entity.projectile.hurtingprojectile.SmallFireball;
import net.minecraft.world.entity.projectile.hurtingprojectile.WitherSkull;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Entity.class)
abstract class EntityMixin {
	@Unique
	private static final float LEGACY_COLLISION_BORDER = 0.1F;

	@Shadow
	protected abstract boolean isInvulnerableToBase(DamageSource source);

	@Shadow
	protected abstract void markHurt();

	@ModifyReturnValue(method = "getPickRadius", at = @At("RETURN"))
	private float rikka$collisionBorder(float radius) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_8)) {
			return radius;
		}
		return (Object) this instanceof ItemFrame && ServerVersion.newerThan(ProtocolVersion.v1_7_6) ? 0.0F : LEGACY_COLLISION_BORDER;
	}

	@Inject(method = "hurtClient", at = @At("HEAD"), cancellable = true)
	private void rikka$hurtProjectilesLikeEntities(DamageSource source, CallbackInfoReturnable<Boolean> callback) {
		if (!((Object) this instanceof AbstractHurtingProjectile) || !ServerVersion.atMost(ProtocolVersion.v1_20_3)) {
			return;
		}
		if ((Object) this instanceof SmallFireball || (Object) this instanceof WitherSkull || (Object) this instanceof DragonFireball || this.isInvulnerableToBase(source)) {
			callback.setReturnValue(false);
			return;
		}
		this.markHurt();
		callback.setReturnValue(source.getEntity() != null);
	}

	@ModifyExpressionValue(method = "interact", at = @At(value = "FIELD", target = "Lnet/minecraft/world/InteractionResult;CONSUME:Lnet/minecraft/world/InteractionResult$Success;", opcode = Opcodes.GETSTATIC))
	private InteractionResult.Success rikka$leashSwings(InteractionResult.Success result) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_9) ? InteractionResult.SUCCESS : result;
	}
}
