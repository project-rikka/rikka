package sh.rikka.client.fidelity.combat;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.util.IdentityHashMap;
import java.util.Locale;
import java.util.Map;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.world.level.block.Block;
import org.jspecify.annotations.Nullable;

public enum LegacyMaterial {
	MINERAL,
	WOOD,
	NETHER_WOOD,
	PLANT,
	REPLACEABLE_PLANT,
	LEAVES,
	VEGETABLE,
	BAMBOO;

	private static final String RESOURCE = "/assets/rikka/fidelity/combat/legacy-materials.json";

	public static @Nullable LegacyMaterial of(Block block) {
		return Table.MATERIALS.get(block);
	}

	private String key() {
		return this.name().toLowerCase(Locale.ROOT);
	}

	private static final class Table {
		private static final Map<Block, LegacyMaterial> MATERIALS = load();

		private static Map<Block, LegacyMaterial> load() {
			JsonObject groups = read().getAsJsonObject();
			Map<Block, LegacyMaterial> materials = new IdentityHashMap<>();
			for (LegacyMaterial material : values()) {
				for (JsonElement id : groups.getAsJsonArray(material.key())) {
					Identifier key = Identifier.withDefaultNamespace(id.getAsString());
					Block block = BuiltInRegistries.BLOCK.getOptional(key)
						.orElseThrow(() -> new IllegalStateException("unknown block " + key + " in legacy material table " + RESOURCE));
					materials.put(block, material);
				}
			}
			return materials;
		}

		private static JsonElement read() {
			try (InputStream stream = LegacyMaterial.class.getResourceAsStream(RESOURCE)) {
				if (stream == null) {
					throw new IllegalStateException("missing legacy material table " + RESOURCE);
				}
				return JsonParser.parseReader(new InputStreamReader(stream, StandardCharsets.UTF_8));
			} catch (IOException failure) {
				throw new UncheckedIOException("failed to read legacy material table", failure);
			}
		}
	}
}
