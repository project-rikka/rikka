package sh.rikka.client.ui.hud;

import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import sh.rikka.client.ui.Smoothed;

public final class RowStack<T extends RowStack.Keyed> {
	private static final float GLIDE_MILLIS = 90.0F;
	private static final float PRESENCE_MILLIS = 70.0F;
	private static final float OFFSET_EPSILON = 0.05F;
	private static final float PRESENCE_EPSILON = 0.02F;

	private final Map<String, Entry<T>> entries = new HashMap<>();
	private List<Row<T>> rows = List.of();

	public interface Keyed {
		String key();
	}

	public record Row<T>(T value, float offset, float presence) {
	}

	private static final class Entry<T> {
		private T value;
		private float target;
		private boolean live = true;
		private final Smoothed offset;
		private final Smoothed presence;

		private Entry(T value, float target) {
			this.value = value;
			this.target = target;
			this.offset = new Smoothed(GLIDE_MILLIS, OFFSET_EPSILON, target);
			this.presence = new Smoothed(PRESENCE_MILLIS, PRESENCE_EPSILON, 0.0F);
		}
	}

	public void arrange(List<T> ordered, float pitch) {
		for (Entry<T> entry : this.entries.values()) {
			entry.live = false;
		}
		for (int index = 0; index < ordered.size(); index++) {
			T value = ordered.get(index);
			float target = index * pitch;
			Entry<T> entry = this.entries.get(value.key());
			if (entry == null) {
				this.entries.put(value.key(), new Entry<>(value, target));
			} else {
				entry.value = value;
				entry.target = target;
				entry.live = true;
			}
		}
	}

	public void advance() {
		List<Row<T>> next = new ArrayList<>(this.entries.size());
		this.entries.values().removeIf(entry -> {
			float presence = entry.presence.update(entry.live ? 1.0F : 0.0F);
			float offset = entry.offset.update(entry.target);
			if (!entry.live && presence <= 0.0F) {
				return true;
			}
			next.add(new Row<>(entry.value, offset, presence));
			return false;
		});
		this.rows = Collections.unmodifiableList(next);
	}

	public List<Row<T>> rows() {
		return this.rows;
	}

	public boolean isSettled() {
		for (Entry<T> entry : this.entries.values()) {
			if (!entry.offset.isSettled() || !entry.presence.isSettled()) {
				return false;
			}
		}
		return true;
	}

	public float reach(float size) {
		float reach = 0.0F;
		for (Row<T> row : this.rows) {
			reach = Math.max(reach, row.offset() + size);
		}
		return reach;
	}

	public static float place(float offset, float size, float extent, boolean fromEnd) {
		return fromEnd ? extent - offset - size : offset;
	}

	public void clear() {
		this.entries.clear();
		this.rows = List.of();
	}
}
