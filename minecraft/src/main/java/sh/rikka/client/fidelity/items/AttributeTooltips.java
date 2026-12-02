package sh.rikka.client.fidelity.items;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.function.Consumer;
import net.minecraft.core.Holder;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.contents.TranslatableContents;
import net.minecraft.world.entity.ai.attributes.AttributeModifier;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.enchantment.Enchantment;
import net.minecraft.world.item.enchantment.EnchantmentHelper;
import net.minecraft.world.item.enchantment.Enchantments;
import net.minecraft.world.item.enchantment.ItemEnchantments;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ServerVersion;

public final class AttributeTooltips {
	private static final String SLOT_HEADER_PREFIX = "item.modifiers.";
	private static final double SHARPNESS_1_8 = 1.25;
	private static final double SHARPNESS_LEVEL_STEP = 0.5;
	private static final ThreadLocal<@Nullable ItemEnchantments> ENCHANTMENTS = new ThreadLocal<>();

	private AttributeTooltips() {
	}

	public static void begin(ItemStack stack) {
		if (ServerVersion.atMost(ProtocolVersion.v1_20_5)) {
			ENCHANTMENTS.set(EnchantmentHelper.getEnchantmentsForCrafting(stack));
		}
	}

	public static void end() {
		ENCHANTMENTS.remove();
	}

	public static Consumer<Component> withoutSlotHeaders(Consumer<Component> consumer) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_8)) {
			return consumer;
		}
		return line -> {
			if (!(line.getContents() instanceof TranslatableContents translatable) || !translatable.getKey().startsWith(SLOT_HEADER_PREFIX)) {
				consumer.accept(line);
			}
		};
	}

	public static boolean adjusts() {
		return ServerVersion.atMost(ProtocolVersion.v1_20_5);
	}

	public static boolean showsBase() {
		return ServerVersion.newerThan(ProtocolVersion.v1_8);
	}

	public static AttributeModifier adjust(AttributeModifier modifier) {
		if (!modifier.is(Item.BASE_ATTACK_DAMAGE_ID)) {
			return modifier;
		}
		double bonus = sharpnessBonus();
		return bonus == 0.0 ? modifier : new AttributeModifier(modifier.id(), modifier.amount() + bonus, modifier.operation());
	}

	private static double sharpnessBonus() {
		ItemEnchantments enchantments = ENCHANTMENTS.get();
		if (enchantments == null) {
			return 0.0;
		}
		for (Holder<Enchantment> enchantment : enchantments.keySet()) {
			if (enchantment.is(Enchantments.SHARPNESS)) {
				int level = enchantments.getLevel(enchantment);
				return ServerVersion.atMost(ProtocolVersion.v1_8)
					? level * SHARPNESS_1_8
					: 1.0 + Math.max(0, level - 1) * SHARPNESS_LEVEL_STEP;
			}
		}
		return 0.0;
	}
}
