package sh.rikka.client.fidelity.items;

import com.google.gson.JsonObject;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersionRange;
import java.util.HashMap;
import java.util.Map;
import net.minecraft.core.Holder;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.alchemy.PotionContents;
import net.minecraft.world.item.enchantment.Enchantment;
import net.minecraft.world.item.enchantment.ItemEnchantments;
import net.minecraft.world.level.block.entity.BannerPattern;
import net.minecraft.world.level.block.entity.BannerPatternLayers;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ServerVersion;

public final class ItemAvailability {
	private static final String DATA = "versioned-registries.json";

	private static ProtocolVersion listedFor = ServerVersion.current();

	private ItemAvailability() {
	}

	public static boolean exists(ItemStack stack) {
		if (!ServerVersion.isTranslated()) {
			return true;
		}
		ProtocolVersion version = ServerVersion.current();
		Ranges ranges = Ranges.INSTANCE;
		if (!ranges.itemExists(stack.getItem(), version)) {
			return false;
		}
		if (enchantmentMissing(ranges, stack.get(DataComponents.ENCHANTMENTS), version)
			|| enchantmentMissing(ranges, stack.get(DataComponents.STORED_ENCHANTMENTS), version)) {
			return false;
		}
		BannerPatternLayers patterns = stack.get(DataComponents.BANNER_PATTERNS);
		if (patterns != null) {
			for (BannerPatternLayers.Layer layer : patterns.layers()) {
				if (!layer.pattern().unwrapKey().map(key -> ranges.patternExists(key, version)).orElse(true)) {
					return false;
				}
			}
		}
		PotionContents potion = stack.get(DataComponents.POTION_CONTENTS);
		if (potion != null) {
			for (MobEffectInstance effect : potion.getAllEffects()) {
				if (!ranges.effectExists(effect.getEffect(), version)) {
					return false;
				}
			}
		}
		return true;
	}

	public static synchronized boolean versionChanged() {
		ProtocolVersion version = ServerVersion.current();
		if (version == listedFor) {
			return false;
		}
		listedFor = version;
		return true;
	}

	public static boolean enchantmentExists(ResourceKey<Enchantment> key) {
		return !ServerVersion.isTranslated() || Ranges.INSTANCE.enchantmentExists(key, ServerVersion.current());
	}

	public static boolean exists(Item item) {
		return !ServerVersion.isTranslated() || Ranges.INSTANCE.itemExists(item, ServerVersion.current());
	}

	private static boolean enchantmentMissing(Ranges ranges, ItemEnchantments enchantments, ProtocolVersion version) {
		if (enchantments == null) {
			return false;
		}
		for (Holder<Enchantment> enchantment : enchantments.keySet()) {
			if (!enchantment.unwrapKey().map(key -> ranges.enchantmentExists(key, version)).orElse(true)) {
				return true;
			}
		}
		return false;
	}

	private static final class Ranges {
		static final Ranges INSTANCE = new Ranges();

		private final Map<Item, ProtocolVersionRange> items = new HashMap<>();
		private final Map<ResourceKey<Enchantment>, ProtocolVersionRange> enchantments = new HashMap<>();
		private final Map<ResourceKey<BannerPattern>, ProtocolVersionRange> patterns = new HashMap<>();
		private final Map<Holder<MobEffect>, ProtocolVersionRange> effects = new HashMap<>();

		private Ranges() {
			JsonObject data = ItemData.load(DATA).getAsJsonObject();
			keys(data.getAsJsonObject("enchantments"), Registries.ENCHANTMENT, this.enchantments);
			keys(data.getAsJsonObject("banner_patterns"), Registries.BANNER_PATTERN, this.patterns);
			JsonObject effectData = data.getAsJsonObject("effects");
			for (String name : effectData.keySet()) {
				BuiltInRegistries.MOB_EFFECT.get(Identifier.parse(name)).ifPresentOrElse(
					effect -> this.effects.put(effect, range(effectData, name)),
					() -> RikkaClient.LOGGER.warn("unknown mob effect {} in {}", name, DATA)
				);
			}
			JsonObject itemData = data.getAsJsonObject("items");
			for (String name : itemData.keySet()) {
				BuiltInRegistries.ITEM.getOptional(Identifier.parse(name)).ifPresentOrElse(
					item -> this.items.put(item, range(itemData, name)),
					() -> RikkaClient.LOGGER.warn("unknown item {} in {}", name, DATA)
				);
			}
		}

		private static <T> void keys(JsonObject object, ResourceKey<? extends net.minecraft.core.Registry<T>> registry, Map<ResourceKey<T>, ProtocolVersionRange> target) {
			for (String name : object.keySet()) {
				target.put(ResourceKey.create(registry, Identifier.parse(name)), range(object, name));
			}
		}

		private static ProtocolVersionRange range(JsonObject object, String name) {
			return ProtocolVersionRange.fromString(object.get(name).getAsString());
		}

		boolean itemExists(Item item, ProtocolVersion version) {
			return contains(this.items.get(item), version);
		}

		boolean enchantmentExists(ResourceKey<Enchantment> key, ProtocolVersion version) {
			return contains(this.enchantments.get(key), version);
		}

		boolean patternExists(ResourceKey<BannerPattern> key, ProtocolVersion version) {
			return contains(this.patterns.get(key), version);
		}

		boolean effectExists(Holder<MobEffect> effect, ProtocolVersion version) {
			return contains(this.effects.get(effect), version);
		}

		private static boolean contains(ProtocolVersionRange range, ProtocolVersion version) {
			return range == null || range.contains(version);
		}
	}
}
