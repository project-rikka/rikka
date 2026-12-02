package sh.rikka.client.fidelity.items;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersionRange;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import net.minecraft.core.Holder;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.Identifier;
import net.minecraft.tags.TagKey;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.RikkaClient;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyFurnaceFuels {
	private static final Object LOCK = new Object();
	private static @Nullable ProtocolVersion resolvedFor;
	private static Set<Item> resolved = Set.of();

	private LegacyFurnaceFuels() {
	}

	public static boolean isFuel(ItemStack stack) {
		synchronized (LOCK) {
			ProtocolVersion version = ServerVersion.current();
			if (resolvedFor != version) {
				resolved = resolve(version);
				resolvedFor = version;
			}
			return resolved.contains(stack.getItem());
		}
	}

	private static Set<Item> resolve(ProtocolVersion version) {
		Set<Item> fuels = new HashSet<>();
		for (Fuel fuel : Fuels.INSTANCE.entries) {
			if (!fuel.versions().contains(version)) {
				continue;
			}
			if (fuel.item() != null) {
				fuels.add(fuel.item());
			} else {
				BuiltInRegistries.ITEM.get(fuel.tag()).ifPresent(items -> {
					for (Holder<Item> item : items) {
						fuels.add(item.value());
					}
				});
			}
		}
		return fuels;
	}

	private record Fuel(@Nullable Item item, @Nullable TagKey<Item> tag, ProtocolVersionRange versions) {
	}

	private static final class Fuels {
		static final Fuels INSTANCE = new Fuels();

		private final List<Fuel> entries = new ArrayList<>();

		private Fuels() {
			JsonArray data = ItemData.load("furnace-fuels-1.11.2.json").getAsJsonObject().getAsJsonArray("");
			for (JsonElement element : data) {
				JsonObject fuel = element.getAsJsonObject();
				ProtocolVersionRange versions = ProtocolVersionRange.fromString(fuel.get("version").getAsString());
				if (fuel.has("tag")) {
					this.entries.add(new Fuel(null, TagKey.create(Registries.ITEM, Identifier.parse(fuel.get("tag").getAsString())), versions));
				} else {
					Identifier id = Identifier.parse(fuel.get("item").getAsString());
					BuiltInRegistries.ITEM.getOptional(id).ifPresentOrElse(
						item -> this.entries.add(new Fuel(item, null, versions)),
						() -> RikkaClient.LOGGER.warn("unknown fuel item {}", id)
					);
				}
			}
		}
	}
}
