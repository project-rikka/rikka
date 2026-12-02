package sh.rikka.client.fidelity.items;

import com.google.gson.JsonElement;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;

public final class ItemData {
	private static final String ROOT = "/assets/rikka/fidelity/items/";

	private ItemData() {
	}

	public static JsonElement load(String name) {
		try (InputStream stream = ItemData.class.getResourceAsStream(ROOT + name)) {
			if (stream == null) {
				throw new IllegalStateException("missing item data " + name);
			}
			return JsonParser.parseReader(new InputStreamReader(stream, StandardCharsets.UTF_8));
		} catch (IOException failure) {
			throw new UncheckedIOException("failed to read item data " + name, failure);
		}
	}
}
