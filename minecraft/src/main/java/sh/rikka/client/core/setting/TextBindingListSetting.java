package sh.rikka.client.core.setting;

import com.mojang.serialization.Codec;
import java.util.ArrayList;
import java.util.List;

public final class TextBindingListSetting extends Setting<List<TextBinding>, TextBindingListSetting> {
	private final List<TextBinding> defaultValue;
	private volatile List<TextBinding> value;

	TextBindingListSetting(String id, String translationKey) {
		super(id, translationKey);
		this.defaultValue = List.of();
		this.value = this.defaultValue;
	}

	public List<TextBinding> get() {
		return this.value;
	}

	public void set(List<TextBinding> value) {
		List<TextBinding> copied = List.copyOf(value);
		if (this.value.equals(copied)) {
			return;
		}
		this.value = copied;
		changed(copied);
	}

	public void add(TextBinding binding) {
		List<TextBinding> next = new ArrayList<>(this.value);
		next.add(binding);
		set(next);
	}

	public void replace(int index, TextBinding binding) {
		List<TextBinding> next = new ArrayList<>(this.value);
		next.set(index, binding);
		set(next);
	}

	public void remove(int index) {
		List<TextBinding> next = new ArrayList<>(this.value);
		next.remove(index);
		set(next);
	}

	public void move(int from, int to) {
		List<TextBinding> next = new ArrayList<>(this.value);
		next.add(to, next.remove(from));
		set(next);
	}

	@Override
	public List<TextBinding> value() {
		return this.value;
	}

	@Override
	public List<TextBinding> defaultValue() {
		return this.defaultValue;
	}

	@Override
	public void setValue(List<TextBinding> value) {
		set(value);
	}

	@Override
	public Codec<List<TextBinding>> codec() {
		return TextBinding.LIST_CODEC;
	}
}
