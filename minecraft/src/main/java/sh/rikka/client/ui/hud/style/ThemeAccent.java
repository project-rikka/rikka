package sh.rikka.client.ui.hud.style;

import net.minecraft.util.ARGB;
import os.rikka.Color;

final class ThemeAccent {
	private static final int FALLBACK_START = 0xFF00D2FF;
	private static final int FALLBACK_END = 0xFF3A7BD5;

	private static volatile int start = FALLBACK_START;
	private static volatile int end = FALLBACK_END;
	private static volatile boolean observed;

	private ThemeAccent() {
	}

	static void observe(Accent accent) {
		start = opaque(accent.start());
		end = opaque(accent.end());
		observed = true;
	}

	static void forget() {
		observed = false;
	}

	static boolean isObserved() {
		return observed;
	}

	static int start() {
		return start;
	}

	static int end() {
		return end;
	}

	private static int opaque(Color color) {
		return ARGB.colorFromFloat(1.0F, color.r(), color.g(), color.b());
	}
}
