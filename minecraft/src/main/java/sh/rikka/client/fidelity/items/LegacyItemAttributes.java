package sh.rikka.client.fidelity.items;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.viaversion.nbt.tag.CompoundTag;
import com.viaversion.nbt.tag.ListTag;
import com.viaversion.viaversion.api.minecraft.item.Item;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;

public final class LegacyItemAttributes {
	private static final String FIX_TAG = "VV|Protocol1_8To1_9|attributeFix";
	private static final String MODIFIERS = "AttributeModifiers";
	private static final String REMOVE_TAG = "RemoveTag";
	private static final String REMOVE_MODIFIERS = "RemoveAttributeModifiers";

	private LegacyItemAttributes() {
	}

	public static void attach(Item item) {
		List<Modifier> modifiers = Data.INSTANCE.byItem.get(item.identifier());
		if (modifiers == null) {
			return;
		}
		CompoundTag fix = new CompoundTag();
		CompoundTag tag = item.tag();
		if (tag == null) {
			tag = new CompoundTag();
			item.setTag(tag);
			fix.putBoolean(REMOVE_TAG, true);
		}
		tag.put(FIX_TAG, fix);
		if (tag.getListTag(MODIFIERS, CompoundTag.class) != null) {
			return;
		}
		ListTag<CompoundTag> list = new ListTag<>(CompoundTag.class);
		for (Modifier modifier : modifiers) {
			list.add(modifier.toTag());
		}
		tag.put(MODIFIERS, list);
		fix.putBoolean(REMOVE_MODIFIERS, true);
	}

	public static void detach(Item item) {
		CompoundTag tag = item.tag();
		if (tag == null) {
			return;
		}
		CompoundTag fix = tag.removeUnchecked(FIX_TAG);
		if (fix == null) {
			return;
		}
		if (fix.contains(REMOVE_MODIFIERS)) {
			tag.remove(MODIFIERS);
		}
		if (fix.contains(REMOVE_TAG)) {
			item.setTag(null);
		}
	}

	private record Modifier(String attribute, String slot, String name, double amount, int operation, UUID id) {
		CompoundTag toTag() {
			CompoundTag tag = new CompoundTag();
			tag.putString("AttributeName", this.attribute);
			tag.putString("Name", this.name);
			tag.putDouble("Amount", this.amount);
			tag.putInt("Operation", this.operation);
			tag.putLong("UUIDMost", this.id.getMostSignificantBits());
			tag.putLong("UUIDLeast", this.id.getLeastSignificantBits());
			tag.putString("Slot", this.slot);
			return tag;
		}
	}

	private static final class Data {
		static final Data INSTANCE = new Data();

		private final Map<Integer, List<Modifier>> byItem = new HashMap<>();

		private Data() {
			JsonObject identifiers = ItemData.load("item-identifiers-1.8.json").getAsJsonObject();
			JsonObject attributes = ItemData.load("item-attributes-1.8.json").getAsJsonObject();
			for (Map.Entry<String, JsonElement> item : attributes.entrySet()) {
				List<Modifier> modifiers = new ArrayList<>();
				for (Map.Entry<String, JsonElement> entry : item.getValue().getAsJsonObject().entrySet()) {
					JsonObject data = entry.getValue().getAsJsonObject();
					modifiers.add(new Modifier(
						entry.getKey(),
						data.get("slot").getAsString(),
						data.get("name").getAsString(),
						data.get("amount").getAsDouble(),
						data.get("operation").getAsInt(),
						UUID.fromString(data.get("id").getAsString())
					));
				}
				this.byItem.put(identifiers.get(item.getKey()).getAsInt(), List.copyOf(modifiers));
			}
		}
	}
}
