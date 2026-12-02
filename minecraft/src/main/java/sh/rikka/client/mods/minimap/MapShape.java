package sh.rikka.client.mods.minimap;

public enum MapShape {
	SQUARE,
	WIDE;

	private static final float WIDE_ASPECT = 9.0F / 16.0F;

	float aspect() {
		return switch (this) {
			case SQUARE -> 1.0F;
			case WIDE -> WIDE_ASPECT;
		};
	}
}
