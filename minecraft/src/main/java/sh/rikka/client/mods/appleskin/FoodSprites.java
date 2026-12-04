package sh.rikka.client.mods.appleskin;

import net.minecraft.resources.Identifier;
import sh.rikka.client.RikkaClient;

final class FoodSprites {
	static final int SIZE = 9;
	static final int PITCH = 8;
	static final int BAR_ICONS = 10;
	static final int BAR_WIDTH = (BAR_ICONS - 1) * PITCH + SIZE;
	static final Identifier SATURATION_FULL = Identifier.fromNamespaceAndPath(RikkaClient.MOD_ID, "appleskin/saturation_full");
	static final Identifier SATURATION_HALF = Identifier.fromNamespaceAndPath(RikkaClient.MOD_ID, "appleskin/saturation_half");

	private static final Identifier EMPTY = Identifier.withDefaultNamespace("hud/food_empty");
	private static final Identifier HALF = Identifier.withDefaultNamespace("hud/food_half");
	private static final Identifier FULL = Identifier.withDefaultNamespace("hud/food_full");
	private static final Identifier EMPTY_HUNGER = Identifier.withDefaultNamespace("hud/food_empty_hunger");
	private static final Identifier HALF_HUNGER = Identifier.withDefaultNamespace("hud/food_half_hunger");
	private static final Identifier FULL_HUNGER = Identifier.withDefaultNamespace("hud/food_full_hunger");
	private static final float FULL_SATURATION_SHARE = 0.75F;
	private static final float HALF_SATURATION_SHARE = 0.25F;

	private FoodSprites() {
	}

	static Identifier empty(boolean rotten) {
		return rotten ? EMPTY_HUNGER : EMPTY;
	}

	static Identifier half(boolean rotten) {
		return rotten ? HALF_HUNGER : HALF;
	}

	static Identifier full(boolean rotten) {
		return rotten ? FULL_HUNGER : FULL;
	}

	static int saturationTier(float icons) {
		if (icons >= FULL_SATURATION_SHARE) {
			return 2;
		}
		return icons >= HALF_SATURATION_SHARE ? 1 : 0;
	}

	static Identifier saturation(int tier) {
		return tier >= 2 ? SATURATION_FULL : SATURATION_HALF;
	}
}
