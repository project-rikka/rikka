package sh.rikka.client.ui.hud;

import os.rikka.Align;
import os.rikka.Element;
import os.rikka.TransitionStyle;
import os.rikka.View;
import sh.rikka.client.ui.hud.style.HudLook;

public final class RollingText {
	private RollingText() {
	}

	public static float width(String text, float size) {
		float width = 0.0F;
		for (int index = 0; index < text.length(); index++) {
			width += cellWidth(text.charAt(index), size);
		}
		return width;
	}

	public static void view(View view, HudLook look, String text, float size, float height, boolean rising, boolean muted) {
		TransitionStyle roll = rising ? TransitionStyle.SLIDE_FROM_BOTTOM : TransitionStyle.SLIDE_FROM_TOP;
		int length = text.length();
		view.row(() -> {
				for (int index = 0; index < length; index++) {
					char character = text.charAt(index);
					int place = length - 1 - index;
					view.box(() -> glyph(view, look, character, size, roll, muted))
						.key("place" + place)
						.width(cellWidth(character, size))
						.height(height)
						.shrink(0.0F)
						.clipContent()
						.transition(TransitionStyle.FADE_SCALE);
				}
			})
			.height(height)
			.alignItems(Align.CENTER)
			.shrink(0.0F);
	}

	private static void glyph(View view, HudLook look, char character, float size, TransitionStyle roll, boolean muted) {
		Element glyph = view.text(String.valueOf(character)).textSize(size).textNoWrap();
		if (muted) {
			look.mutedText(glyph);
		} else {
			look.text(glyph);
		}
		glyph.key("glyph" + character).transition(roll);
	}

	private static float cellWidth(char character, float size) {
		return SteadyText.width(String.valueOf(character), size);
	}
}
