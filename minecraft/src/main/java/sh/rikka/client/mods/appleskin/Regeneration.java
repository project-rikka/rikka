package sh.rikka.client.mods.appleskin;

import net.minecraft.world.food.FoodConstants;

final class Regeneration {
	private static final int MAX_TICKS = 24000;

	private Regeneration() {
	}

	static float natural(float health, float maxHealth, int food, float saturation, float exhaustion) {
		float healed = 0.0F;
		float current = health;
		int level = food;
		float saturated = saturation;
		float tired = exhaustion;
		int timer = 0;
		for (int tick = 0; tick < MAX_TICKS && current < maxHealth; tick++) {
			if (tired > FoodConstants.EXHAUSTION_DROP) {
				tired -= FoodConstants.EXHAUSTION_DROP;
				if (saturated > 0.0F) {
					saturated = Math.max(saturated - 1.0F, 0.0F);
				} else {
					level = Math.max(level - 1, 0);
				}
			}
			if (saturated > 0.0F && level >= FoodConstants.MAX_FOOD) {
				if (++timer >= FoodConstants.HEALTH_TICK_COUNT_SATURATED) {
					float spent = Math.min(saturated, FoodConstants.EXHAUSTION_HEAL);
					float gain = Math.min(spent / FoodConstants.EXHAUSTION_HEAL, maxHealth - current);
					current += gain;
					healed += gain;
					tired += spent;
					timer = 0;
				}
			} else if (level >= FoodConstants.HEAL_LEVEL) {
				if (++timer >= FoodConstants.HEALTH_TICK_COUNT) {
					float gain = Math.min(1.0F, maxHealth - current);
					current += gain;
					healed += gain;
					tired += FoodConstants.EXHAUSTION_HEAL;
					timer = 0;
				}
			} else {
				break;
			}
		}
		return healed;
	}
}
