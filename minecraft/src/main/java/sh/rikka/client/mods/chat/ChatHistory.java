package sh.rikka.client.mods.chat;

public enum ChatHistory {
	VANILLA(100),
	EXTENDED(500),
	LONG(1000),
	HUGE(5000),
	UNLIMITED(Integer.MAX_VALUE);

	private final int lines;

	ChatHistory(int lines) {
		this.lines = lines;
	}

	int lines() {
		return this.lines;
	}
}
