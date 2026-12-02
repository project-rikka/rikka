package sh.rikka.client.fidelity.movement;

import net.minecraft.world.entity.EntityAttachment;
import net.minecraft.world.entity.EntityAttachments;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.EntityTypes;

public final class LegacyBabyDimensions {
	public static final EntityDimensions AXOLOTL = EntityDimensions.scalable(0.5F, 0.25F).withEyeHeight(0.2F);
	public static final EntityDimensions CHICKEN = EntityDimensions.scalable(0.3F, 0.4F).withEyeHeight(0.28F);
	public static final EntityDimensions DROWNED = smallHumanoid(0.775F, 0.1875F);
	public static final EntityDimensions HUSK = smallHumanoid(0.825F, 0.1875F);
	public static final EntityDimensions PIGLIN = smallHumanoid(0.78F, 0.1875F);
	public static final EntityDimensions ZOMBIE = smallHumanoid(0.775F, 0.1875F);
	public static final EntityDimensions ZOMBIE_VILLAGER = smallHumanoid(0.67F, 0.125F);
	public static final EntityDimensions ZOMBIFIED_PIGLIN = smallHumanoid(0.78F, 0.1875F);
	public static final EntityDimensions VILLAGER = EntityDimensions.scalable(0.49F, 0.99F).withEyeHeight(0.63F);
	public static final EntityDimensions GOAT_LONG_JUMP = EntityDimensions.scalable(0.9F, 1.3F).scale(0.7F);

	private static final float HALF = 0.5F;
	private static final float FOX_SCALE = 0.6F;
	private static final float FOX_EYE_HEIGHT = 0.2975F;
	private static final float OLD_ZOMBIE_EYE_HEIGHT = 0.93F;
	private static final float OLD_ZOMBIFIED_PIGLIN_EYE_HEIGHT = 0.97F;
	private static final float PANDA_PASSENGER_HEIGHT = 0.40625F;
	private static final float HORSE_PASSENGER_RAISE = 0.125F;
	private static final float SKELETON_HORSE_PASSENGER_DROP = 0.03125F;
	private static final float CHESTED_HORSE_PASSENGER_DROP = 0.15625F;

	private LegacyBabyDimensions() {
	}

	public static EntityDimensions fox() {
		return EntityTypes.FOX.getDimensions().scale(FOX_SCALE).withEyeHeight(FOX_EYE_HEIGHT);
	}

	public static EntityDimensions oldFox() {
		return EntityTypes.FOX.getDimensions().scale(HALF).withEyeHeight(FOX_EYE_HEIGHT);
	}

	public static EntityDimensions oldZombie() {
		return EntityTypes.ZOMBIE.getDimensions().scale(HALF).withEyeHeight(OLD_ZOMBIE_EYE_HEIGHT);
	}

	public static EntityDimensions oldZombifiedPiglin() {
		return EntityTypes.ZOMBIFIED_PIGLIN.getDimensions().scale(HALF).withEyeHeight(OLD_ZOMBIFIED_PIGLIN_EYE_HEIGHT);
	}

	public static EntityDimensions panda() {
		return EntityTypes.PANDA.getDimensions().scale(HALF).withAttachments(passengerAt(PANDA_PASSENGER_HEIGHT));
	}

	public static EntityDimensions oldHorse() {
		return halfWithPassenger(EntityTypes.HORSE, HORSE_PASSENGER_RAISE);
	}

	public static EntityDimensions oldSkeletonHorse() {
		return halfWithPassenger(EntityTypes.SKELETON_HORSE, -SKELETON_HORSE_PASSENGER_DROP);
	}

	public static EntityDimensions oldChestedHorse(EntityType<?> type) {
		return halfWithPassenger(type, -CHESTED_HORSE_PASSENGER_DROP);
	}

	private static EntityDimensions halfWithPassenger(EntityType<?> type, float passengerOffset) {
		return type.getDimensions().withAttachments(passengerAt(type.getHeight() + passengerOffset)).scale(HALF);
	}

	private static EntityDimensions smallHumanoid(float eyeHeight, float vehicleHeight) {
		return EntityDimensions.scalable(0.49F, 0.99F)
			.withEyeHeight(eyeHeight)
			.withAttachments(EntityAttachments.builder().attach(EntityAttachment.VEHICLE, 0.0F, vehicleHeight, 0.0F));
	}

	private static EntityAttachments.Builder passengerAt(float height) {
		return EntityAttachments.builder().attach(EntityAttachment.PASSENGER, 0.0F, height, 0.0F);
	}
}
