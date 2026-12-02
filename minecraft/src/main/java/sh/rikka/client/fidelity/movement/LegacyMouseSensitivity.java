package sh.rikka.client.fidelity.movement;

public final class LegacyMouseSensitivity {
	private static final int SLIDER_WIDTH = 150;
	private static final int SLIDER_HANDLE_WIDTH = 8;
	private static final int TRAVEL = SLIDER_WIDTH - SLIDER_HANDLE_WIDTH;

	private LegacyMouseSensitivity() {
	}

	public static double sliderValue(double sensitivity) {
		int handlePosition = (int) (TRAVEL * (float) sensitivity);
		return handlePosition / (float) TRAVEL;
	}
}
