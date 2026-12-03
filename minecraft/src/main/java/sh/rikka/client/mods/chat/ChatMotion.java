package sh.rikka.client.mods.chat;

import java.util.ArrayDeque;
import java.util.Deque;
import net.minecraft.client.multiplayer.chat.GuiMessage;
import net.minecraft.util.Mth;
import net.minecraft.util.Util;
import sh.rikka.client.ui.Smoothed;

final class ChatMotion {
	private static final float SCROLL_MILLIS = 55.0F;
	private static final float FOCUS_MILLIS = 70.0F;
	private static final float ARRIVAL_MILLIS = 260.0F;
	private static final float SETTLED = 0.002F;
	private static final float MAX_SLIDE_ROWS = 3.0F;
	private static final float NANOS_PER_MILLI = 1.0E6F;

	private final ChatMod mod;
	private final Smoothed scroll = new Smoothed(SCROLL_MILLIS, SETTLED, 0.0F);
	private final Smoothed focus = new Smoothed(FOCUS_MILLIS, SETTLED, 0.0F);
	private final Deque<Arrival> arrivals = new ArrayDeque<>();

	ChatMotion(ChatMod mod) {
		this.mod = mod;
	}

	private record Arrival(GuiMessage message, long startedAt) {
	}

	boolean enabled() {
		return this.mod.smooth.get();
	}

	float scroll(int position) {
		if (!enabled()) {
			this.scroll.snap(position);
			return position;
		}
		return Math.max(0.0F, this.scroll.update(position, SCROLL_MILLIS / speed()));
	}

	float focus(boolean focused) {
		float target = focused ? 1.0F : 0.0F;
		if (!enabled()) {
			this.focus.snap(target);
			return target;
		}
		return this.focus.update(target, FOCUS_MILLIS / speed());
	}

	void added(GuiMessage message, int lines, int position, boolean fresh) {
		if (!enabled()) {
			return;
		}
		float lifted = Math.min(this.scroll.value() + lines, position + MAX_SLIDE_ROWS);
		this.scroll.setValue(lifted);
		if (fresh) {
			this.arrivals.addLast(new Arrival(message, Util.getNanos()));
		}
	}

	void removed(int lines) {
		if (enabled() && lines > 0) {
			this.scroll.setValue(this.scroll.value() - lines);
		}
	}

	float arrival(GuiMessage message) {
		if (this.arrivals.isEmpty()) {
			return 1.0F;
		}
		float duration = ARRIVAL_MILLIS / speed();
		long now = Util.getNanos();
		while (!this.arrivals.isEmpty() && elapsed(this.arrivals.peekFirst(), now) >= duration) {
			this.arrivals.removeFirst();
		}
		for (Arrival arrival : this.arrivals) {
			if (arrival.message == message) {
				float progress = Mth.clamp(elapsed(arrival, now) / duration, 0.0F, 1.0F);
				return progress * progress * (3.0F - 2.0F * progress);
			}
		}
		return 1.0F;
	}

	void clear() {
		this.arrivals.clear();
	}

	private static float elapsed(Arrival arrival, long now) {
		return Math.max(0L, now - arrival.startedAt) / NANOS_PER_MILLI;
	}

	private float speed() {
		return Math.max(this.mod.animationSpeed.getFloat(), 0.05F);
	}
}
