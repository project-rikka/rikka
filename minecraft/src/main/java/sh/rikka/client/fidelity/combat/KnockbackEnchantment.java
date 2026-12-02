package sh.rikka.client.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.registries.Registries;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.enchantment.EnchantmentHelper;
import net.minecraft.world.item.enchantment.Enchantments;
import sh.rikka.client.protocol.ServerVersion;

public final class KnockbackEnchantment {
	private static final float LEVEL_TO_KNOCKBACK = 0.5F;

	private KnockbackEnchantment() {
	}

	public static boolean appliesOnClient() {
		return ServerVersion.atMost(ProtocolVersion.v1_20_5);
	}

	public static float clientKnockback(Player player) {
		return player.registryAccess()
			.lookupOrThrow(Registries.ENCHANTMENT)
			.get(Enchantments.KNOCKBACK)
			.map(knockback -> EnchantmentHelper.getItemEnchantmentLevel(knockback, player.getWeaponItem()) * LEVEL_TO_KNOCKBACK)
			.orElse(0.0F);
	}
}
