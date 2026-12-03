package sh.rikka.client.mods.potion;

import os.rikka.Rikka;
import sh.rikka.client.ui.hud.SteadyText;

final class TextWidths {
	private final float nameSize;
	private final float timeSize;

	TextWidths(float nameSize, float timeSize) {
		this.nameSize = nameSize;
		this.timeSize = timeSize;
	}

	float name(String text) {
		return (float) Math.ceil(Rikka.textWidth(text, this.nameSize));
	}

	float time(String text) {
		return SteadyText.width(text, this.timeSize);
	}
}
