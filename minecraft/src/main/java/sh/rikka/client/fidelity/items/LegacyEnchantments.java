package sh.rikka.client.fidelity.items;

import java.util.Map;
import java.util.Optional;
import java.util.function.Consumer;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderLookup;
import net.minecraft.network.chat.CommonComponents;
import sh.rikka.client.protocol.ServerVersion;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.Registries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.Tag;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.util.Mth;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.enchantment.Enchantment;
import net.minecraft.world.item.enchantment.Enchantments;
import org.jspecify.annotations.Nullable;

public final class LegacyEnchantments {
	private static final int MAX_NBT_LEVEL = 255;
	private static final String LEVEL_KEY = "enchantment.level.";
	private static final String ENCHANTMENTS_TAG = "Enchantments";
	private static final String STORED_ENCHANTMENTS_TAG = "StoredEnchantments";
	private static final Map<String, ResourceKey<Enchantment>> REGISTRY = Map.ofEntries(
		Map.entry("protection", Enchantments.PROTECTION),
		Map.entry("fire_protection", Enchantments.FIRE_PROTECTION),
		Map.entry("feather_falling", Enchantments.FEATHER_FALLING),
		Map.entry("blast_protection", Enchantments.BLAST_PROTECTION),
		Map.entry("projectile_protection", Enchantments.PROJECTILE_PROTECTION),
		Map.entry("respiration", Enchantments.RESPIRATION),
		Map.entry("aqua_affinity", Enchantments.AQUA_AFFINITY),
		Map.entry("thorns", Enchantments.THORNS),
		Map.entry("depth_strider", Enchantments.DEPTH_STRIDER),
		Map.entry("frost_walker", Enchantments.FROST_WALKER),
		Map.entry("binding_curse", Enchantments.BINDING_CURSE),
		Map.entry("sharpness", Enchantments.SHARPNESS),
		Map.entry("smite", Enchantments.SMITE),
		Map.entry("bane_of_arthropods", Enchantments.BANE_OF_ARTHROPODS),
		Map.entry("knockback", Enchantments.KNOCKBACK),
		Map.entry("fire_aspect", Enchantments.FIRE_ASPECT),
		Map.entry("looting", Enchantments.LOOTING),
		Map.entry("sweeping", Enchantments.SWEEPING_EDGE),
		Map.entry("efficiency", Enchantments.EFFICIENCY),
		Map.entry("silk_touch", Enchantments.SILK_TOUCH),
		Map.entry("unbreaking", Enchantments.UNBREAKING),
		Map.entry("fortune", Enchantments.FORTUNE),
		Map.entry("power", Enchantments.POWER),
		Map.entry("punch", Enchantments.PUNCH),
		Map.entry("flame", Enchantments.FLAME),
		Map.entry("infinity", Enchantments.INFINITY),
		Map.entry("luck_of_the_sea", Enchantments.LUCK_OF_THE_SEA),
		Map.entry("lure", Enchantments.LURE),
		Map.entry("loyalty", Enchantments.LOYALTY),
		Map.entry("impaling", Enchantments.IMPALING),
		Map.entry("riptide", Enchantments.RIPTIDE),
		Map.entry("channeling", Enchantments.CHANNELING),
		Map.entry("multishot", Enchantments.MULTISHOT),
		Map.entry("quick_charge", Enchantments.QUICK_CHARGE),
		Map.entry("piercing", Enchantments.PIERCING),
		Map.entry("mending", Enchantments.MENDING),
		Map.entry("soul_speed", Enchantments.SOUL_SPEED),
		Map.entry("swift_sneak", Enchantments.SWIFT_SNEAK),
		Map.entry("vanishing_curse", Enchantments.VANISHING_CURSE)
	);

	private LegacyEnchantments() {
	}

	public static Optional<ResourceKey<Enchantment>> byId(String id) {
		Identifier parsed = Identifier.tryParse(id);
		if (parsed == null || !Identifier.DEFAULT_NAMESPACE.equals(parsed.getNamespace())) {
			return Optional.empty();
		}
		return Optional.ofNullable(REGISTRY.get(parsed.getPath()));
	}

	public static Component withLegacyLevel(Component name, Holder<Enchantment> enchantment, int level) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_8) || level != 1 || enchantment.value().getMaxLevel() != 1) {
			return name;
		}
		return name.copy().append(CommonComponents.SPACE).append(Component.translatable(LEVEL_KEY + level));
	}

	private static int levelOf(CompoundTag enchantment) {
		int level = enchantment.getIntOr("lvl", 0);
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			return (short) level;
		}
		return ServerVersion.atMost(ProtocolVersion.v1_16_4) ? level : Mth.clamp(level, 0, MAX_NBT_LEVEL);
	}

	public static @Nullable String tagName(DataComponentType<?> type) {
		if (type == DataComponents.ENCHANTMENTS) {
			return ENCHANTMENTS_TAG;
		}
		return type == DataComponents.STORED_ENCHANTMENTS ? STORED_ENCHANTMENTS_TAG : null;
	}

	public static void appendTooltip(String name, CompoundTag tag, Item.TooltipContext context, Consumer<Component> tooltip) {
		HolderLookup.Provider registries = context.registries();
		ListTag enchantments = tag.getList(name).orElse(null);
		if (enchantments == null || registries == null) {
			return;
		}
		for (Tag element : enchantments) {
			if (!(element instanceof CompoundTag enchantment)) {
				continue;
			}
			int level = levelOf(enchantment);
			byId(enchantment.getStringOr("id", "")).filter(ItemAvailability::enchantmentExists).flatMap(key -> registries.lookupOrThrow(Registries.ENCHANTMENT).get(key))
				.ifPresent(reference -> tooltip.accept(Enchantment.getFullname(reference, level)));
		}
	}
}
