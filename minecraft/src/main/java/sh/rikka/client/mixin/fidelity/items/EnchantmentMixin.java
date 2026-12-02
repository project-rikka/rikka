package sh.rikka.client.mixin.fidelity.items;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.core.Holder;
import net.minecraft.network.chat.Component;
import net.minecraft.world.item.enchantment.Enchantment;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.items.LegacyEnchantments;

@Mixin(Enchantment.class)
abstract class EnchantmentMixin {
	@ModifyReturnValue(method = "getFullname", at = @At("RETURN"))
	private static Component rikka$legacyLevel(Component name, Holder<Enchantment> enchantment, int level) {
		return LegacyEnchantments.withLegacyLevel(name, enchantment, level);
	}
}
