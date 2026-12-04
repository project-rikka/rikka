package sh.rikka.client.core.setting;

import com.mojang.serialization.Codec;
import java.util.List;

public final class StringListSetting extends EntryListSetting<StringListSetting> {
	private static final Codec<List<String>> CODEC = Codec.STRING.listOf().xmap(List::copyOf, List::copyOf);

	StringListSetting(String id, String translationKey, List<String> defaultValue) {
		super(id, translationKey, List.copyOf(defaultValue));
	}

	public boolean contains(String entry) {
		return value().contains(entry);
	}

	@Override
	List<String> accepted(List<String> entries) {
		return List.copyOf(entries);
	}

	@Override
	public Codec<List<String>> codec() {
		return CODEC;
	}
}
