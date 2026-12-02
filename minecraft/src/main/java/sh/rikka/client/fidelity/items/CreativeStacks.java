package sh.rikka.client.fidelity.items;

import com.viaversion.nbt.tag.CompoundTag;
import com.viaversion.nbt.tag.ListTag;
import com.viaversion.nbt.tag.NumberTag;
import com.viaversion.nbt.tag.StringTag;
import com.viaversion.viaversion.api.minecraft.item.Item;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.alchemy.Potion;
import net.minecraft.world.item.alchemy.PotionContents;
import net.minecraft.world.item.enchantment.Enchantment;
import net.minecraft.world.item.enchantment.ItemEnchantments;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ItemTranslator;

final class CreativeStacks {
	private static final Pattern POTION = Pattern.compile("Potion:\"([^\"]+)\"");
	private static final Pattern BASE = Pattern.compile("Base:(\\d+)");
	private static final Pattern PAIR = Pattern.compile("\\{[^{}]*}");
	private static final Pattern PAIR_ID = Pattern.compile("id:(?:(\\d+)s|\"([^\"]+)\")");
	private static final Pattern PAIR_LEVEL = Pattern.compile("lvl:(\\d+)s");
	private static final String BOOK = "book:";
	private static final String POTION_FEATURE = "potion:";
	private static final String BASE_FEATURE = "base:";
	private static final Map<String, String> RENAMES = Map.of(
		"minecraft:grass", "minecraft:short_grass",
		"minecraft:grass_path", "minecraft:dirt_path",
		"minecraft:zombie_pigman_spawn_egg", "minecraft:zombified_piglin_spawn_egg",
		"minecraft:chain", "minecraft:iron_chain",
		"minecraft:scute", "minecraft:turtle_scute",
		"minecraft:sweeping", "minecraft:sweeping_edge"
	);

	private record Candidate(ItemStack stack, Set<String> features) {
	}

	private final ProtocolVersion version;
	private final HolderLookup.Provider registries;
	private final boolean numeric;
	private final Map<String, List<Candidate>> index = new HashMap<>();

	CreativeStacks(ProtocolVersion version, HolderLookup.Provider registries) {
		this.version = version;
		this.registries = registries;
		this.numeric = CreativeLayouts.usesNumericIds(version);
		if (this.numeric) {
			this.buildIndex();
		}
	}

	@Nullable ItemStack resolve(CreativeLayout.Entry entry) {
		ItemStack stack = this.numeric ? this.byRepresentation(entry) : this.byIdentifier(entry);
		if (stack == null) {
			RikkaClient.LOGGER.debug("no stack for creative entry {}:{} {}", entry.name(), entry.damage(), entry.nbt());
		}
		return stack;
	}

	private @Nullable ItemStack byRepresentation(CreativeLayout.Entry entry) {
		List<Candidate> candidates = this.index.get(entry.id() + ":" + entry.damage());
		if (candidates == null) {
			return null;
		}
		Set<String> wanted = recorded(entry.nbt());
		for (Candidate candidate : candidates) {
			if (candidate.features().equals(wanted)) {
				return candidate.stack().copy();
			}
		}
		return wanted.isEmpty() ? candidates.get(0).stack().copy() : null;
	}

	private @Nullable ItemStack byIdentifier(CreativeLayout.Entry entry) {
		Identifier id = Identifier.tryParse(RENAMES.getOrDefault(entry.name(), entry.name()));
		net.minecraft.world.item.Item item = id == null ? null : BuiltInRegistries.ITEM.getOptional(id).orElse(null);
		if (item == null || item == Items.AIR || !ItemAvailability.exists(item)) {
			return null;
		}
		ItemStack stack = item.getDefaultInstance();
		String nbt = entry.nbt();
		if (nbt == null) {
			return stack;
		}
		Matcher potion = POTION.matcher(nbt);
		if (potion.find()) {
			Identifier potionId = Identifier.tryParse(potion.group(1));
			Holder<Potion> holder = potionId == null ? null : BuiltInRegistries.POTION.get(potionId).orElse(null);
			if (holder == null) {
				return null;
			}
			stack.set(DataComponents.POTION_CONTENTS, new PotionContents(holder));
		}
		if (nbt.contains("StoredEnchantments")) {
			ItemEnchantments.Mutable enchantments = new ItemEnchantments.Mutable(ItemEnchantments.EMPTY);
			for (String[] pair : enchantmentPairs(nbt)) {
				Identifier enchantment = Identifier.tryParse(RENAMES.getOrDefault(pair[0], pair[0]));
				Holder<Enchantment> holder = enchantment == null ? null
					: this.registries.lookupOrThrow(Registries.ENCHANTMENT).get(ResourceKey.create(Registries.ENCHANTMENT, enchantment)).orElse(null);
				if (holder == null) {
					return null;
				}
				enchantments.set(holder, Integer.parseInt(pair[1]));
			}
			stack.set(DataComponents.STORED_ENCHANTMENTS, enchantments.toImmutable());
		}
		return stack;
	}

	private void buildIndex() {
		for (net.minecraft.world.item.Item item : BuiltInRegistries.ITEM) {
			if (item != Items.AIR && ItemAvailability.exists(item)) {
				this.add(item.getDefaultInstance());
			}
		}
		for (net.minecraft.world.item.Item kind : List.of(Items.POTION, Items.SPLASH_POTION, Items.LINGERING_POTION, Items.TIPPED_ARROW)) {
			for (Holder<Potion> potion : BuiltInRegistries.POTION.listElements().toList()) {
				ItemStack stack = new ItemStack(kind);
				stack.set(DataComponents.POTION_CONTENTS, new PotionContents(potion));
				this.add(stack);
			}
		}
		for (Holder<Enchantment> enchantment : this.registries.lookupOrThrow(Registries.ENCHANTMENT).listElements().toList()) {
			for (int level = 1; level <= enchantment.value().getMaxLevel(); level++) {
				ItemStack book = new ItemStack(Items.ENCHANTED_BOOK);
				ItemEnchantments.Mutable enchantments = new ItemEnchantments.Mutable(ItemEnchantments.EMPTY);
				enchantments.set(enchantment, level);
				book.set(DataComponents.STORED_ENCHANTMENTS, enchantments.toImmutable());
				this.add(book);
			}
		}
	}

	private void add(ItemStack stack) {
		Item represented = ItemTranslator.toServer(stack, this.version);
		if (represented != null) {
			this.index.computeIfAbsent(represented.identifier() + ":" + represented.data(), key -> new ArrayList<>())
				.add(new Candidate(stack, represented(represented.tag())));
		}
	}

	private static Set<String> represented(@Nullable CompoundTag tag) {
		Set<String> features = new HashSet<>();
		if (tag == null) {
			return features;
		}
		ListTag<CompoundTag> books = tag.getListTag("StoredEnchantments", CompoundTag.class);
		if (books != null) {
			for (CompoundTag book : books) {
				NumberTag number = book.getNumberTag("id");
				StringTag name = book.getStringTag("id");
				NumberTag level = book.getNumberTag("lvl");
				if (level != null && (number != null || name != null)) {
					features.add(BOOK + (number != null ? Integer.toString(number.asInt()) : name.getValue()) + ":" + level.asInt());
				}
			}
		}
		StringTag potion = tag.getStringTag("Potion");
		if (potion != null) {
			features.add(POTION_FEATURE + potion.getValue());
		}
		CompoundTag entity = tag.getCompoundTag("BlockEntityTag");
		NumberTag base = entity == null ? null : entity.getNumberTag("Base");
		if (base != null) {
			features.add(BASE_FEATURE + base.asInt());
		}
		return features;
	}

	private static Set<String> recorded(@Nullable String nbt) {
		Set<String> features = new HashSet<>();
		if (nbt == null) {
			return features;
		}
		if (nbt.contains("StoredEnchantments")) {
			for (String[] pair : enchantmentPairs(nbt)) {
				features.add(BOOK + pair[0] + ":" + pair[1]);
			}
		}
		Matcher potion = POTION.matcher(nbt);
		if (potion.find()) {
			features.add(POTION_FEATURE + potion.group(1));
		}
		Matcher base = BASE.matcher(nbt);
		if (base.find()) {
			features.add(BASE_FEATURE + base.group(1));
		}
		return features;
	}

	private static List<String[]> enchantmentPairs(String nbt) {
		List<String[]> pairs = new ArrayList<>();
		Matcher blocks = PAIR.matcher(nbt.substring(nbt.indexOf("StoredEnchantments")));
		while (blocks.find()) {
			Matcher id = PAIR_ID.matcher(blocks.group());
			Matcher level = PAIR_LEVEL.matcher(blocks.group());
			if (id.find() && level.find()) {
				pairs.add(new String[]{id.group(1) != null ? id.group(1) : id.group(2), level.group(1)});
			}
		}
		return pairs;
	}
}
