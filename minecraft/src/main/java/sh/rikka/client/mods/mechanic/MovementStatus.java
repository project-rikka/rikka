package sh.rikka.client.mods.mechanic;

import java.util.Locale;

enum MovementStatus {
	FLYING_BOOSTED("rocket_launch"),
	FLYING("flight"),
	DESCENDING("flight_land"),
	RIDING("airline_seat_recline_normal"),
	DISMOUNTING("logout"),
	SNEAKING_TOGGLED("keyboard_double_arrow_down"),
	SNEAKING_HELD("keyboard_double_arrow_down"),
	SPRINTING_ALWAYS("sprint"),
	SPRINTING_TOGGLED("sprint"),
	SPRINTING_HELD("sprint"),
	SPRINTING_VANILLA("sprint");

	private final String icon;
	private final String translationSuffix;

	MovementStatus(String icon) {
		this.icon = icon;
		this.translationSuffix = "status." + name().toLowerCase(Locale.ROOT);
	}

	String icon() {
		return this.icon;
	}

	String translationSuffix() {
		return this.translationSuffix;
	}
}
