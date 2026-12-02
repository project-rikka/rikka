package sh.rikka.client.fidelity.world;

import java.util.Locale;

public final class ClientLocale {
	private static final char REGION_SEPARATOR = '_';

	private ClientLocale() {
	}

	public static String uppercaseRegion(String locale) {
		int separator = locale.indexOf(REGION_SEPARATOR);
		if (separator < 0) {
			return locale;
		}
		return locale.substring(0, separator + 1) + locale.substring(separator + 1).toUpperCase(Locale.ROOT);
	}
}
