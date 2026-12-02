package sh.rikka.client.fidelity.items;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.core.Holder;
import net.minecraft.resources.ResourceKey;
import net.minecraft.tags.BlockTags;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.AttributeInstance;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.enchantment.Enchantment;
import net.minecraft.world.item.enchantment.EnchantmentHelper;
import net.minecraft.world.item.enchantment.Enchantments;
import sh.rikka.client.protocol.ServerVersion;

public final class EnchantmentAttributes {
	private static final double DEPTH_STRIDER_LEVELS = 3.0;
	private static final double SNEAK_SPEED_BASE = 0.3;
	private static final double SWIFT_SNEAK_STEP = 0.15;
	private static final double SUBMERGED_MINING_DEFAULT = 0.2;
	private static final double SUBMERGED_MINING_AQUA_AFFINITY = 1.0;
	private static final double BASE_SAFE_FALL_DISTANCE = 3.0;

	private EnchantmentAttributes() {
	}

	public static void tick(ClientLevel level) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_20_5)) {
			return;
		}
		for (Entity entity : level.entitiesForRendering()) {
			if (entity.isLocalInstanceAuthoritative() && entity instanceof LivingEntity living) {
				set(living, Attributes.WATER_MOVEMENT_EFFICIENCY, level(Enchantments.DEPTH_STRIDER, living) / DEPTH_STRIDER_LEVELS);
				updateMovementEfficiency(living);
			}
		}
		for (Player player : level.players()) {
			if (player.isLocalInstanceAuthoritative()) {
				updatePlayer(player);
			}
		}
	}

	public static void updateMovementEfficiency(LivingEntity entity) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_20_5)) {
			return;
		}
		boolean onSoulSpeedBlock = entity.level().getBlockState(entity.getBlockPosBelowThatAffectsMyMovement()).is(BlockTags.SOUL_SPEED_BLOCKS);
		set(entity, Attributes.MOVEMENT_EFFICIENCY, onSoulSpeedBlock && level(Enchantments.SOUL_SPEED, entity) > 0 ? 1 : 0);
	}

	private static void updatePlayer(Player player) {
		int efficiency = level(Enchantments.EFFICIENCY, player);
		set(player, Attributes.MINING_EFFICIENCY, efficiency > 0 ? efficiency * efficiency + 1.0 : 0.0);
		set(player, Attributes.SNEAKING_SPEED, SNEAK_SPEED_BASE + level(Enchantments.SWIFT_SNEAK, player) * SWIFT_SNEAK_STEP);
		set(player, Attributes.SUBMERGED_MINING_SPEED, level(Enchantments.AQUA_AFFINITY, player) <= 0 ? SUBMERGED_MINING_DEFAULT : SUBMERGED_MINING_AQUA_AFFINITY);
		set(player, Attributes.ATTACK_KNOCKBACK, level(Enchantments.KNOCKBACK, player));
		if (ServerVersion.atMost(ProtocolVersion.v1_20_3)) {
			MobEffectInstance jumpBoost = player.getEffect(MobEffects.JUMP_BOOST);
			set(player, Attributes.SAFE_FALL_DISTANCE, BASE_SAFE_FALL_DISTANCE + (jumpBoost == null ? 0.0 : jumpBoost.getAmplifier() + 1));
		}
	}

	private static int level(ResourceKey<Enchantment> enchantment, LivingEntity entity) {
		return EnchantmentHelper.getEnchantmentLevel(entity.level().registryAccess().getOrThrow(enchantment), entity);
	}

	private static void set(LivingEntity entity, Holder<Attribute> attribute, double value) {
		AttributeInstance instance = entity.getAttribute(attribute);
		instance.removeModifiers();
		instance.setBaseValue(value);
	}
}
