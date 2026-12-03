package sh.rikka.client.core.setting;

import com.mojang.blaze3d.platform.InputConstants;
import com.mojang.serialization.Codec;
import com.mojang.serialization.codecs.RecordCodecBuilder;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;
import java.util.Set;

public record TextBinding(String text, InputConstants.Key key, Set<KeyModifier> modifiers, boolean enabled) {
	public static final int MAX_LENGTH = 256;

	private static final Codec<Set<KeyModifier>> MODIFIERS = EnumCodecs.of(KeyModifier.class).listOf().xmap(
		TextBinding::modifierSet, set -> new ArrayList<>(set)
	);
	public static final Codec<TextBinding> CODEC = RecordCodecBuilder.create(instance -> instance.group(
		Codec.string(0, MAX_LENGTH).fieldOf("text").forGetter(TextBinding::text),
		KeybindSetting.KEY_CODEC.optionalFieldOf("key", InputConstants.UNKNOWN).forGetter(TextBinding::key),
		MODIFIERS.optionalFieldOf("modifiers", Set.of()).forGetter(TextBinding::modifiers),
		Codec.BOOL.optionalFieldOf("enabled", true).forGetter(TextBinding::enabled)
	).apply(instance, TextBinding::new));
	public static final Codec<List<TextBinding>> LIST_CODEC = CODEC.listOf().xmap(List::copyOf, List::copyOf);

	public TextBinding {
		if (text.length() > MAX_LENGTH) {
			throw new IllegalArgumentException("text is longer than " + MAX_LENGTH + " characters");
		}
		modifiers = modifierSet(modifiers);
	}

	public static TextBinding blank() {
		return new TextBinding("", InputConstants.UNKNOWN, Set.of(), true);
	}

	private static Set<KeyModifier> modifierSet(Collection<KeyModifier> modifiers) {
		Set<KeyModifier> copied = EnumSet.noneOf(KeyModifier.class);
		copied.addAll(modifiers);
		return Collections.unmodifiableSet(copied);
	}

	public TextBinding withText(String text) {
		return new TextBinding(text, this.key, this.modifiers, this.enabled);
	}

	public TextBinding withKey(InputConstants.Key key, Set<KeyModifier> modifiers) {
		return new TextBinding(this.text, key, modifiers, this.enabled);
	}

	public TextBinding withEnabled(boolean enabled) {
		return new TextBinding(this.text, this.key, this.modifiers, enabled);
	}

	public boolean isBound() {
		return !this.key.equals(InputConstants.UNKNOWN);
	}

	public boolean matches(InputConstants.Key pressed, Set<KeyModifier> held) {
		return this.enabled && isBound() && this.key.equals(pressed) && held.containsAll(this.modifiers);
	}

	public String keyName() {
		StringBuilder name = new StringBuilder();
		for (KeyModifier modifier : this.modifiers) {
			name.append(modifier.label().getString()).append(" + ");
		}
		return name.append(this.key.getDisplayName().getString()).toString();
	}
}
