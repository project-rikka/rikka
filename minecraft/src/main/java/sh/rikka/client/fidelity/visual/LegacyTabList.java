package sh.rikka.client.fidelity.visual;

import java.util.Collection;
import java.util.Comparator;
import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;
import net.minecraft.client.multiplayer.PlayerInfo;

public final class LegacyTabList {
	public static final int TOP = 10;
	public static final int ROW_HEIGHT = 9;
	public static final int SCORE_GAP = 5;
	public static final int PING_WIDTH = 12;

	private static final int DEFAULT_MAX_PLAYERS = 20;
	private static final int MAX_ROWS = 20;
	private static final int TOTAL_WIDTH = 300;
	private static final int MAX_COLUMN_WIDTH = 150;
	private static final Comparator<PlayerInfo> JOIN_ORDER = Comparator.comparingInt(info -> ((LegacyTabEntry) info).rikka$tabIndex());
	private static final AtomicInteger NEXT_INDEX = new AtomicInteger();

	private static volatile int maxPlayers = DEFAULT_MAX_PLAYERS;

	private LegacyTabList() {
	}

	public static void reset() {
		NEXT_INDEX.set(0);
		maxPlayers = DEFAULT_MAX_PLAYERS;
	}

	public static int nextIndex() {
		return NEXT_INDEX.getAndIncrement();
	}

	public static void setMaxPlayers(int players) {
		maxPlayers = players;
	}

	public static int maxPlayers() {
		return maxPlayers;
	}

	public static List<PlayerInfo> entries(Collection<PlayerInfo> listed) {
		return listed.stream().filter(info -> info.getLatency() >= 0).sorted(JOIN_ORDER).limit(maxPlayers).toList();
	}

	public static Layout layout(int slots, int screenWidth) {
		int columns = 1;
		int rows = slots;
		while (rows > MAX_ROWS) {
			columns++;
			rows = (slots + columns - 1) / columns;
		}

		int columnWidth = Math.min(TOTAL_WIDTH / columns, MAX_COLUMN_WIDTH);
		return new Layout(columns, rows, columnWidth, (screenWidth - columns * columnWidth) / 2);
	}

	public record Layout(int columns, int rows, int columnWidth, int left) {
	}
}
