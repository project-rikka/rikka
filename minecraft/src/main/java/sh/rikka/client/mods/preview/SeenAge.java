package sh.rikka.client.mods.preview;

import net.minecraft.network.chat.Component;

final class SeenAge {
	private static final String PREFIX = "rikka.preview.seen.";
	private static final long JUST_NOW = 10;
	private static final long MINUTE = 60;
	private static final long HOUR = 60 * MINUTE;
	private static final long DAY = 24 * HOUR;
	private static final long MILLIS_PER_SECOND = 1000;

	private SeenAge() {
	}

	static Component describe(long seenMillis) {
		long seconds = Math.max(0, (System.currentTimeMillis() - seenMillis) / MILLIS_PER_SECOND);
		if (seconds < JUST_NOW) {
			return Component.translatable(PREFIX + "now");
		}
		if (seconds < MINUTE) {
			return Component.translatable(PREFIX + "seconds", seconds);
		}
		if (seconds < HOUR) {
			return Component.translatable(PREFIX + "minutes", seconds / MINUTE);
		}
		if (seconds < DAY) {
			return Component.translatable(PREFIX + "hours", seconds / HOUR);
		}
		return Component.translatable(PREFIX + "days", seconds / DAY);
	}
}
