package sh.rikka.client.core.setting;

import java.util.ArrayList;
import java.util.List;

public abstract sealed class EntryListSetting<S extends EntryListSetting<S>> extends Setting<List<String>, S>
	permits StringListSetting, LanguageListSetting {
	private final List<String> defaultValue;
	private volatile List<String> value;

	EntryListSetting(String id, String translationKey, List<String> defaultValue) {
		super(id, translationKey);
		this.defaultValue = defaultValue;
		this.value = defaultValue;
	}

	abstract List<String> accepted(List<String> entries);

	public List<String> get() {
		return this.value;
	}

	public void set(List<String> entries) {
		List<String> accepted = accepted(entries);
		if (this.value.equals(accepted)) {
			return;
		}
		this.value = accepted;
		changed(accepted);
	}

	public void add(String entry) {
		List<String> next = new ArrayList<>(this.value);
		next.add(entry);
		set(next);
	}

	public void remove(String entry) {
		List<String> next = new ArrayList<>(this.value);
		if (next.remove(entry)) {
			set(next);
		}
	}

	@Override
	public final List<String> value() {
		return this.value;
	}

	@Override
	public final List<String> defaultValue() {
		return this.defaultValue;
	}

	@Override
	public final void setValue(List<String> value) {
		set(value);
	}
}
