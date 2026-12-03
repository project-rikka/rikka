package sh.rikka.client.ui.hud;

import os.rikka.Rikka;

public final class SteadyText {
	private static final float PROBE_SIZE = 13.0F;
	private static char widestDigit;

	private SteadyText() {
	}

	public static float width(String text, float size) {
		char digit = widestDigit();
		StringBuilder steady = new StringBuilder(text.length());
		text.chars().forEach(character -> steady.append(Character.isDigit(character) ? digit : (char) character));
		return (float) Math.ceil(Rikka.textWidth(steady.toString(), size));
	}

	private static char widestDigit() {
		if (widestDigit == 0) {
			char widest = '0';
			float widestWidth = 0.0F;
			for (char digit = '0'; digit <= '9'; digit++) {
				float width = Rikka.textWidth(String.valueOf(digit), PROBE_SIZE);
				if (width > widestWidth) {
					widest = digit;
					widestWidth = width;
				}
			}
			widestDigit = widest;
		}
		return widestDigit;
	}
}
