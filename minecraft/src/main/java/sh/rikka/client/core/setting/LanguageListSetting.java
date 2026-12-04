package sh.rikka.client.core.setting;

import com.mojang.serialization.Codec;
import com.mojang.serialization.DataResult;
import java.util.LinkedHashSet;
import java.util.List;
import sh.rikka.client.service.translate.Languages;

public final class LanguageListSetting extends EntryListSetting<LanguageListSetting> {
	private static final Codec<List<String>> CODEC = Codec.STRING.listOf().flatXmap(LanguageListSetting::validated, DataResult::success);

	LanguageListSetting(String id, String translationKey, List<String> defaultValue) {
		super(id, translationKey, distinct(offered(defaultValue, "default of " + id + " holds an unknown language: ")));
	}

	private static List<String> offered(List<String> tags, String failure) {
		for (String tag : tags) {
			if (!Languages.isTarget(tag)) {
				throw new IllegalArgumentException(failure + tag);
			}
		}
		return tags;
	}

	private static DataResult<List<String>> validated(List<String> tags) {
		List<String> known = distinct(tags.stream().filter(Languages::isTarget).toList());
		if (known.size() == tags.size()) {
			return DataResult.success(known);
		}
		return DataResult.error(() -> "unknown or repeated languages in " + tags, known);
	}

	private static List<String> distinct(List<String> tags) {
		return List.copyOf(new LinkedHashSet<>(tags));
	}

	@Override
	List<String> accepted(List<String> tags) {
		return distinct(offered(tags, id() + " does not offer language "));
	}

	@Override
	public Codec<List<String>> codec() {
		return CODEC;
	}
}
