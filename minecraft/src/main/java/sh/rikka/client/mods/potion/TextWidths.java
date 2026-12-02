package sh.rikka.client.mods.potion;

import os.rikka.Rikka;

final class TextWidths {
	private final float nameSize;
	private final float timeSize;
	private char widestDigit;

	TextWidths(float nameSize, float timeSize) {
		this.nameSize = nameSize;
		this.timeSize = timeSize;
	}

	float name(String text) {
		return (float) Math.ceil(Rikka.textWidth(text, this.nameSize));
	}

	float time(String text) {
		char digit = widestDigit();
		StringBuilder steady = new StringBuilder(text.length());
		text.chars().forEach(character -> steady.append(Character.isDigit(character) ? digit : (char) character));
		return (float) Math.ceil(Rikka.textWidth(steady.toString(), this.timeSize));
	}

	private char widestDigit() {
		if (this.widestDigit == 0) {
			char widest = '0';
			float widestWidth = 0.0F;
			for (char digit = '0'; digit <= '9'; digit++) {
				float width = Rikka.textWidth(String.valueOf(digit), this.timeSize);
				if (width > widestWidth) {
					widest = digit;
					widestWidth = width;
				}
			}
			this.widestDigit = widest;
		}
		return this.widestDigit;
	}
}
