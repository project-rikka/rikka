package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.tags.TagKey;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Abilities;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.material.Fluid;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.combat.KnockbackEnchantment;
import sh.rikka.client.fidelity.combat.LegacyMining;
import sh.rikka.client.fidelity.combat.MiningSubmersion;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Player.class)
abstract class PlayerMixin {
	@Shadow
	@Final
	private Abilities abilities;

	@ModifyReturnValue(method = "getAttackStrengthScale", at = @At("RETURN"))
	private float rikka$noAttackCooldown(float scale) {
		return ServerVersion.atMost(ProtocolVersion.v1_8) ? 1.0F : scale;
	}

	@ModifyReturnValue(method = "getItemSwapScale", at = @At("RETURN"))
	private float rikka$noSwapCooldown(float scale) {
		return ServerVersion.atMost(ProtocolVersion.v1_8) ? 1.0F : scale;
	}

	@ModifyReturnValue(method = "isCreative", at = @At("RETURN"))
	private boolean rikka$creativeByAbilities(boolean creative) {
		return ServerVersion.atMost(ProtocolVersion.v1_8) ? this.abilities.instabuild : creative;
	}

	@ModifyReturnValue(method = "canEat", at = @At("RETURN"))
	private boolean rikka$noEatingWhileInvulnerable(boolean canEat) {
		return canEat && !(this.abilities.invulnerable && ServerVersion.atMost(ProtocolVersion.v1_14_4));
	}

	@ModifyExpressionValue(method = "getDestroySpeed", at = @At(value = "INVOKE", target = "Ljava/lang/Math;pow(DD)D"))
	private double rikka$legacyMiningFatigue(double scale) {
		if (!LegacyMining.hasLegacyFatigue()) {
			return scale;
		}
		Player player = (Player) (Object) this;
		return LegacyMining.fatigueScale(player.getEffect(MobEffects.MINING_FATIGUE).getAmplifier());
	}

	@WrapOperation(method = "getDestroySpeed", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;isEyeInFluid(Lnet/minecraft/tags/TagKey;)Z"))
	private boolean rikka$legacyEyeInWater(Player player, TagKey<Fluid> fluid, Operation<Boolean> original) {
		if (!ServerVersion.isTranslated()) {
			return original.call(player, fluid);
		}
		return !MiningSubmersion.usesEnchantmentRule() && MiningSubmersion.eyeInWater(player);
	}

	@ModifyReturnValue(method = "getDestroySpeed", at = @At("RETURN"))
	private float rikka$legacySubmergedMining(float speed) {
		return MiningSubmersion.usesEnchantmentRule() ? MiningSubmersion.applyEnchantmentRule((Player) (Object) this, speed) : speed;
	}

	@WrapOperation(method = "tryToStartFallFlying", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;isInLiquid()Z"))
	private boolean rikka$glideFromLava(Player player, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v26_2) ? player.isInWater() : original.call(player);
	}

	@WrapOperation(method = "attack", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;deflectProjectile(Lnet/minecraft/world/entity/Entity;)Z"))
	private boolean rikka$attackProjectilesLikeEntities(Player player, Entity entity, Operation<Boolean> original) {
		return !ServerVersion.atMost(ProtocolVersion.v1_20_3) && original.call(player, entity);
	}

	@ModifyExpressionValue(method = "attack", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;getKnockback(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/world/damagesource/DamageSource;)F"))
	private float rikka$predictKnockbackEnchantment(float knockback) {
		return KnockbackEnchantment.appliesOnClient() ? KnockbackEnchantment.clientKnockback((Player) (Object) this) : knockback;
	}

	@WrapOperation(method = "canCriticalAttack", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;isSprinting()Z"))
	private boolean rikka$criticalWhileSprinting(Player player, Operation<Boolean> original) {
		return !ServerVersion.atMost(ProtocolVersion.v1_8) && original.call(player);
	}
}
