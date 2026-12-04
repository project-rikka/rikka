package sh.rikka.client.mods.hud.panel;

enum VitalsUnit {
	POINTS(1.0F),
	ICONS(0.5F);

	private final float factor;

	VitalsUnit(float factor) {
		this.factor = factor;
	}

	float of(float points) {
		return points * this.factor;
	}
}
