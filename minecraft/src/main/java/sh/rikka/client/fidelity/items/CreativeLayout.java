package sh.rikka.client.fidelity.items;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.ArrayList;
import java.util.List;
import org.jspecify.annotations.Nullable;

public record CreativeLayout(List<Tab> tabs) {
	public record Entry(String name, int id, int damage, @Nullable String nbt) {
	}

	public record Tab(String key, String title, boolean top, int column, boolean special, Entry icon, List<Entry> items) {
	}

	public static CreativeLayout load(String file) {
		JsonObject root = ItemData.load("creative/" + file).getAsJsonObject();
		JsonArray names = root.getAsJsonArray("names");
		JsonArray ids = root.getAsJsonArray("ids");
		List<Tab> tabs = new ArrayList<>();
		for (JsonElement element : root.getAsJsonArray("tabs")) {
			JsonObject tab = element.getAsJsonObject();
			List<Entry> items = new ArrayList<>();
			for (JsonElement item : tab.getAsJsonArray("items")) {
				items.add(entry(names, ids, item.getAsJsonArray()));
			}
			tabs.add(new Tab(
				tab.get("key").getAsString(),
				tab.get("name").getAsString(),
				tab.get("top").getAsBoolean(),
				tab.get("column").getAsInt(),
				tab.get("special").getAsBoolean(),
				entry(names, ids, tab.getAsJsonArray("icon")),
				List.copyOf(items)
			));
		}
		return new CreativeLayout(List.copyOf(tabs));
	}

	private static Entry entry(JsonArray names, JsonArray ids, JsonArray item) {
		int index = item.get(0).getAsInt();
		return new Entry(
			names.get(index).getAsString(),
			ids.get(index).getAsInt(),
			item.get(1).getAsInt(),
			item.size() > 2 ? item.get(2).getAsString() : null
		);
	}
}
