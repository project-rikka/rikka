package sh.rikka.client.mods.chat;

public enum TimeFormat {
	HOUR_24("HH:mm", "HH:mm:ss"),
	HOUR_12("h:mm a", "h:mm:ss a");

	private final String minutes;
	private final String seconds;

	TimeFormat(String minutes, String seconds) {
		this.minutes = minutes;
		this.seconds = seconds;
	}

	String pattern(boolean withSeconds) {
		return withSeconds ? this.seconds : this.minutes;
	}
}
