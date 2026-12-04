package sh.rikka.client.mods.hud.panel;

enum VitalStat {
	HEALTH("favorite"),
	ABSORPTION("shield_with_heart"),
	FOOD("restaurant"),
	SATURATION("nutrition");

	private final String icon;

	VitalStat(String icon) {
		this.icon = icon;
	}

	String icon() {
		return this.icon;
	}
}
