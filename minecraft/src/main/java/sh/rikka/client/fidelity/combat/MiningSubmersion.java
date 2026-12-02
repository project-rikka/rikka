package sh.rikka.client.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.registries.Registries;
import net.minecraft.tags.FluidTags;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.enchantment.EnchantmentHelper;
import net.minecraft.world.item.enchantment.Enchantments;
import sh.rikka.client.protocol.ServerVersion;

public final class MiningSubmersion {
	private static final float SUBMERGED_DIVISOR = 5.0F;
	private static final EquipmentSlot[] ARMOR = {EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS, EquipmentSlot.FEET};

	private MiningSubmersion() {
	}

	public static boolean usesEnchantmentRule() {
		return ServerVersion.atMost(ProtocolVersion.v1_20_5);
	}

	public static float applyEnchantmentRule(Player player, float speed) {
		return player.isEyeInFluid(FluidTags.WATER) && !hasAquaAffinity(player) ? speed / SUBMERGED_DIVISOR : speed;
	}

	private static boolean hasAquaAffinity(Player player) {
		var aquaAffinity = player.level().registryAccess().lookupOrThrow(Registries.ENCHANTMENT).getOrThrow(Enchantments.AQUA_AFFINITY);
		for (EquipmentSlot slot : ARMOR) {
			if (EnchantmentHelper.getItemEnchantmentLevel(aquaAffinity, player.getItemBySlot(slot)) > 0) {
				return true;
			}
		}
		return false;
	}
}
