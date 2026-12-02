package sh.rikka.client.fidelity.items;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import sh.rikka.client.protocol.ServerVersion;

public final class BookLimits {
	private static final int PAGE_LENGTH_1_13_2 = 255;
	private static final int PAGE_LENGTH_1_21_4 = 1023;
	private static final int PAGE_COUNT_1_13_2 = 50;
	private static final int TITLE_LENGTH_1_15_2 = 16;
	private static final int PAGE_LINES_1_7 = 13;
	private static final int WRAP_WIDTH_GROWTH_1_13_2 = 2;
	private static final int TEXT_SHIFT_1_13_2 = 1;

	private BookLimits() {
	}

	public static int pageLength(int current) {
		if (ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return PAGE_LENGTH_1_13_2;
		}
		return ServerVersion.atMost(ProtocolVersion.v1_21_4) ? PAGE_LENGTH_1_21_4 : current;
	}

	public static int pageCount(int current) {
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? PAGE_COUNT_1_13_2 : current;
	}

	public static int titleLength(int current) {
		return ServerVersion.atMost(ProtocolVersion.v1_15_2) ? TITLE_LENGTH_1_15_2 : current;
	}

	public static int pageLines(int current) {
		return ServerVersion.atMost(ProtocolVersion.v1_7_6) ? PAGE_LINES_1_7 : current;
	}

	public static int boxWidth(int current) {
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? current + WRAP_WIDTH_GROWTH_1_13_2 : current;
	}

	public static int boxLeft(int current) {
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? current + TEXT_SHIFT_1_13_2 : current;
	}
}
