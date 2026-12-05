package sh.rikka.client.mods.mechanic;

import java.util.concurrent.TimeUnit;

final class ToggleKey {
	private static final long HOLD_NANOS = TimeUnit.MILLISECONDS.toNanos(250L);

	enum Engagement {
		OFF,
		HELD,
		TOGGLED
	}

	private boolean toggled;
	private boolean pressTurnedOn;
	private long pressedAt;

	void press(long now) {
		this.pressTurnedOn = !this.toggled;
		this.toggled = !this.toggled;
		this.pressedAt = now;
	}

	void release(long now) {
		if (this.pressTurnedOn && isHold(now)) {
			this.toggled = false;
		}
		this.pressTurnedOn = false;
	}

	void clear() {
		this.toggled = false;
		this.pressTurnedOn = false;
	}

	boolean isToggled() {
		return this.toggled;
	}

	Engagement engagement(boolean down, long now) {
		if (this.toggled && !(down && this.pressTurnedOn && isHold(now))) {
			return Engagement.TOGGLED;
		}
		return down ? Engagement.HELD : Engagement.OFF;
	}

	private boolean isHold(long now) {
		return now - this.pressedAt >= HOLD_NANOS;
	}
}
