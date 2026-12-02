package sh.rikka.client.fidelity.visual;

public final class LegacySensitivity {
	private static final int LEGACY_SLIDER_WIDTH = 150 - 8;
	private static final int LEGACY_PERCENT_SCALE = 200;

	private LegacySensitivity() {
	}

	public static int percent(double sensitivity) {
		int pixels = (int) (LEGACY_SLIDER_WIDTH * sensitivity);
		return (int) (pixels / (float) LEGACY_SLIDER_WIDTH * LEGACY_PERCENT_SCALE);
	}
}
