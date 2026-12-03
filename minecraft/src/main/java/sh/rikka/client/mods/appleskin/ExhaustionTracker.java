package sh.rikka.client.mods.appleskin;

import net.minecraft.client.player.LocalPlayer;
import net.minecraft.tags.FluidTags;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.food.FoodConstants;
import net.minecraft.world.food.FoodData;
import org.jspecify.annotations.Nullable;

final class ExhaustionTracker {
	private static final float HUNGER_EFFECT = 0.005F;
	private static final float CENTIMETRES = 100.0F;
	private static final float EPSILON = 1.0E-5F;
	private static final int MAX_PENDING_DROPS = 4;

	private @Nullable LocalPlayer player;
	private double lastX;
	private double lastY;
	private double lastZ;
	private int lastFood;
	private float lastSaturation;
	private float exhaustion;
	private int pendingDrops;
	private int regenerationTimer;

	float exhaustion() {
		return this.exhaustion;
	}

	void reset() {
		this.player = null;
		this.exhaustion = 0.0F;
		this.pendingDrops = 0;
		this.regenerationTimer = 0;
	}

	void add(float amount) {
		this.exhaustion += amount;
	}

	void jumped(LocalPlayer jumper) {
		add(jumper.isSprinting() ? FoodConstants.EXHAUSTION_SPRINT_JUMP : FoodConstants.EXHAUSTION_JUMP);
	}

	void tick(LocalPlayer current) {
		FoodData food = current.getFoodData();
		if (current != this.player) {
			reset();
			this.player = current;
			this.lastX = current.getX();
			this.lastY = current.getY();
			this.lastZ = current.getZ();
			this.lastFood = food.getFoodLevel();
			this.lastSaturation = food.getSaturationLevel();
			return;
		}
		observeDrops(food);
		move(current);
		hunger(current);
		regenerate(current, food);
		wrap();
	}

	private void observeDrops(FoodData food) {
		int level = food.getFoodLevel();
		float saturation = food.getSaturationLevel();
		int drops = Math.max(0, this.lastFood - level);
		if (saturation < this.lastSaturation - EPSILON) {
			drops += (int) Math.ceil(this.lastSaturation - saturation - EPSILON);
		}
		if (drops > 0) {
			if (this.pendingDrops >= drops) {
				this.pendingDrops -= drops;
			} else {
				this.pendingDrops = 0;
				this.exhaustion = 0.0F;
			}
		}
		this.lastFood = level;
		this.lastSaturation = saturation;
	}

	private void move(LocalPlayer current) {
		double dx = current.getX() - this.lastX;
		double dy = current.getY() - this.lastY;
		double dz = current.getZ() - this.lastZ;
		this.lastX = current.getX();
		this.lastY = current.getY();
		this.lastZ = current.getZ();
		if (current.isPassenger() || dx == 0.0 && dy == 0.0 && dz == 0.0) {
			return;
		}
		int distance = Math.round((float) Math.sqrt(dx * dx + dy * dy + dz * dz) * CENTIMETRES);
		int horizontal = Math.round((float) Math.sqrt(dx * dx + dz * dz) * CENTIMETRES);
		if (current.isSwimming() || current.isEyeInFluid(FluidTags.WATER)) {
			add(FoodConstants.EXHAUSTION_SWIM * distance / CENTIMETRES);
		} else if (current.isInWater()) {
			add(FoodConstants.EXHAUSTION_SWIM * horizontal / CENTIMETRES);
		} else if (!current.onClimbable() && current.onGround() && current.isSprinting()) {
			add(FoodConstants.EXHAUSTION_SPRINT * horizontal / CENTIMETRES);
		}
	}

	private void hunger(LocalPlayer current) {
		MobEffectInstance hunger = current.getEffect(MobEffects.HUNGER);
		if (hunger != null) {
			add(HUNGER_EFFECT * (hunger.getAmplifier() + 1));
		}
	}

	private void regenerate(LocalPlayer current, FoodData food) {
		boolean hurt = current.getHealth() < current.getMaxHealth();
		int level = food.getFoodLevel();
		float saturation = food.getSaturationLevel();
		if (hurt && saturation > 0.0F && level >= FoodConstants.MAX_FOOD) {
			if (++this.regenerationTimer >= FoodConstants.HEALTH_TICK_COUNT_SATURATED) {
				add(Math.min(saturation, FoodConstants.EXHAUSTION_HEAL));
				this.regenerationTimer = 0;
			}
		} else if (hurt && level >= FoodConstants.HEAL_LEVEL) {
			if (++this.regenerationTimer >= FoodConstants.HEALTH_TICK_COUNT) {
				add(FoodConstants.EXHAUSTION_HEAL);
				this.regenerationTimer = 0;
			}
		} else {
			this.regenerationTimer = 0;
		}
	}

	private void wrap() {
		while (this.exhaustion > FoodConstants.EXHAUSTION_DROP) {
			this.exhaustion -= FoodConstants.EXHAUSTION_DROP;
			this.pendingDrops = Math.min(this.pendingDrops + 1, MAX_PENDING_DROPS);
		}
	}
}
