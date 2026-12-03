package sh.rikka.client.ui.menu.settings;

import com.mojang.blaze3d.platform.InputConstants;
import java.util.Set;
import java.util.function.BiConsumer;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.core.setting.KeyModifier;

public final class KeyCapture {
	private @Nullable Object owner;
	private @Nullable BiConsumer<InputConstants.Key, Set<KeyModifier>> sink;
	private InputConstants.@Nullable Key pendingModifier;

	public boolean isActive() {
		return this.owner != null;
	}

	boolean captures(Object owner) {
		return this.owner == owner;
	}

	void toggle(Object owner, BiConsumer<InputConstants.Key, Set<KeyModifier>> sink) {
		if (this.owner == owner) {
			cancel();
		} else {
			this.owner = owner;
			this.sink = sink;
			this.pendingModifier = null;
		}
	}

	public void cancel() {
		this.owner = null;
		this.sink = null;
		this.pendingModifier = null;
	}

	public void press(InputConstants.Key key) {
		if (KeyModifier.isModifierKey(key)) {
			this.pendingModifier = key;
		} else {
			finish(key, KeyModifier.held());
		}
	}

	public void release(InputConstants.Key key) {
		if (key.equals(this.pendingModifier)) {
			finish(key, Set.of());
		}
	}

	private void finish(InputConstants.Key key, Set<KeyModifier> modifiers) {
		BiConsumer<InputConstants.Key, Set<KeyModifier>> captured = this.sink;
		if (captured == null) {
			throw new IllegalStateException("no key is being captured");
		}
		cancel();
		captured.accept(key, modifiers);
	}
}
