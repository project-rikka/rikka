package sh.rikka.client.fidelity.items;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import sh.rikka.client.protocol.ServerVersion;

public final class BookLimits {
	private static final int PAGE_LENGTH_1_13_2 = 255;
	private static final int PAGE_COUNT_1_13_2 = 50;
	private static final int TITLE_LENGTH_1_12_2 = 16;
	private static final int PAGE_LINES_1_7 = 13;

	private BookLimits() {
	}

	public static int pageLength(int current) {
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? PAGE_LENGTH_1_13_2 : current;
	}

	public static int pageCount(int current) {
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? PAGE_COUNT_1_13_2 : current;
	}

	public static int titleLength(int current) {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2) ? TITLE_LENGTH_1_12_2 : current;
	}

	public static int pageLines(int current) {
		return ServerVersion.atMost(ProtocolVersion.v1_7_6) ? PAGE_LINES_1_7 : current;
	}
}
