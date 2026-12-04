package sh.rikka.client.mods.appleskin;

import net.minecraft.core.component.DataComponents;
import net.minecraft.util.Mth;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.food.FoodConstants;
import net.minecraft.world.food.FoodProperties;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.component.Consumable;
import net.minecraft.world.item.consume_effects.ApplyStatusEffectsConsumeEffect;
import net.minecraft.world.item.consume_effects.ConsumeEffect;
import org.jspecify.annotations.Nullable;

record FoodValues(int hunger, float saturation, boolean rotten, float regenerated) {
	private static final int REGENERATION_BASE_INTERVAL = 50;

	static @Nullable FoodValues of(ItemStack stack) {
		FoodProperties food = stack.get(DataComponents.FOOD);
		Consumable consumable = stack.get(DataComponents.CONSUMABLE);
		if (food == null || consumable == null) {
			return null;
		}
		boolean rotten = false;
		float regenerated = 0.0F;
		for (ConsumeEffect effect : consumable.onConsumeEffects()) {
			if (effect instanceof ApplyStatusEffectsConsumeEffect apply) {
				for (MobEffectInstance instance : apply.effects()) {
					if (instance.getEffect().value() == MobEffects.HUNGER.value() && apply.probability() > 0.0F) {
						rotten = true;
					}
					if (instance.getEffect().value() == MobEffects.REGENERATION.value()) {
						regenerated += apply.probability() * regenerationHealing(instance);
					}
				}
			}
		}
		return new FoodValues(food.nutrition(), food.saturation(), rotten, regenerated);
	}

	private static float regenerationHealing(MobEffectInstance instance) {
		if (instance.isInfiniteDuration()) {
			return 0.0F;
		}
		int interval = REGENERATION_BASE_INTERVAL >> Math.min(instance.getAmplifier(), Integer.SIZE - 1);
		return interval > 0 ? instance.getDuration() / interval : instance.getDuration();
	}

	int foodAfter(int food) {
		return Mth.clamp(food + this.hunger, 0, FoodConstants.MAX_FOOD);
	}

	float saturationAfter(int foodAfter, float saturation) {
		return Mth.clamp(saturation + this.saturation, 0.0F, foodAfter);
	}
}
