package sh.rikka.client.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.entity.animal.allay.Allay;
import net.minecraft.world.entity.animal.camel.Camel;
import net.minecraft.world.entity.animal.chicken.Chicken;
import net.minecraft.world.entity.animal.equine.AbstractChestedHorse;
import net.minecraft.world.entity.animal.equine.AbstractHorse;
import net.minecraft.world.entity.animal.equine.Llama;
import net.minecraft.world.entity.animal.equine.SkeletonHorse;
import net.minecraft.world.entity.animal.sniffer.Sniffer;
import net.minecraft.world.entity.boss.enderdragon.EnderDragon;
import net.minecraft.world.entity.decoration.ArmorStand;
import net.minecraft.world.entity.monster.Endermite;
import net.minecraft.world.entity.monster.PatrollingMonster;
import net.minecraft.world.entity.monster.Phantom;
import net.minecraft.world.entity.monster.Ravager;
import net.minecraft.world.entity.monster.Shulker;
import net.minecraft.world.entity.monster.Silverfish;
import net.minecraft.world.entity.monster.Strider;
import net.minecraft.world.entity.monster.Vex;
import net.minecraft.world.entity.monster.Zoglin;
import net.minecraft.world.entity.monster.hoglin.Hoglin;
import net.minecraft.world.entity.monster.piglin.AbstractPiglin;
import net.minecraft.world.entity.monster.piglin.Piglin;
import net.minecraft.world.entity.monster.skeleton.AbstractSkeleton;
import net.minecraft.world.entity.monster.spider.Spider;
import net.minecraft.world.entity.monster.zombie.Zombie;
import net.minecraft.world.entity.monster.zombie.ZombifiedPiglin;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.entity.vehicle.boat.AbstractBoat;
import net.minecraft.world.entity.vehicle.boat.AbstractChestBoat;
import net.minecraft.world.entity.vehicle.boat.Boat;
import net.minecraft.world.entity.vehicle.minecart.AbstractMinecart;
import net.minecraft.world.phys.Vec3;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyRidingOffsets {
	private static final float MOUNT_HEIGHT_FACTOR = 0.75F;
	private static final double LEGACY_BOAT_SEAT_HEIGHT = -0.3;
	private static final double LEGACY_BOAT_SEAT_DISTANCE = 0.4;
	private static final float BOAT_SEAT_HEIGHT = -0.1F;
	private static final float RAFT_SEAT_HEIGHT = 0.25F;
	private static final float REMOVED_SEAT_HEIGHT = 0.01F;
	private static final float CHEST_BOAT_SEAT_OFFSET = 0.15F;
	private static final float FRONT_SEAT_OFFSET = 0.2F;
	private static final float BACK_SEAT_OFFSET = -0.6F;
	private static final float ANIMAL_SEAT_SHIFT = 0.2F;
	private static final int DRAGON_BODY_PART = 2;

	private LegacyRidingOffsets() {
	}

	public static Vec3 mountedOffset(Entity vehicle, @Nullable Entity passenger) {
		double yOffset = vehicle.getBbHeight() * MOUNT_HEIGHT_FACTOR;
		switch (vehicle) {
			case AbstractBoat boat -> {
				if (!boat.hasPassenger(passenger)) {
					return Vec3.ZERO;
				}
				if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
					double angle = boat.getYRot() * Math.PI / 180.0;
					return new Vec3(Math.cos(angle) * LEGACY_BOAT_SEAT_DISTANCE, LEGACY_BOAT_SEAT_HEIGHT, Math.sin(angle) * LEGACY_BOAT_SEAT_DISTANCE);
				}
				if (boat.isRemoved()) {
					yOffset = REMOVED_SEAT_HEIGHT;
				} else {
					yOffset = boat.getType() == EntityTypes.BAMBOO_RAFT || boat.getType() == EntityTypes.BAMBOO_CHEST_RAFT ? RAFT_SEAT_HEIGHT : BOAT_SEAT_HEIGHT;
				}
				double xOffset = boat instanceof AbstractChestBoat ? CHEST_BOAT_SEAT_OFFSET : 0.0F;
				if (boat.getPassengers().size() > 1) {
					xOffset = boat.getPassengers().indexOf(passenger) == 0 ? FRONT_SEAT_OFFSET : BACK_SEAT_OFFSET;
					if (passenger instanceof Animal) {
						xOffset += ANIMAL_SEAT_SHIFT;
					}
				}
				return new Vec3(xOffset, yOffset, 0.0).yRot(-(float) (Math.PI / 2));
			}
			case Camel camel -> {
				return camelOffset(camel, passenger);
			}
			case Chicken chicken -> {
				return new Vec3(0.0, chicken.getY(0.5) - chicken.getY(), -0.1F);
			}
			case EnderDragon dragon -> yOffset = dragon.getSubEntities()[DRAGON_BODY_PART].getBbHeight();
			case Hoglin hoglin -> yOffset = hoglin.getBbHeight() - (hoglin.isBaby() ? 0.2F : 0.15F);
			case Llama llama -> {
				return new Vec3(0.0, llama.getBbHeight() * 0.6F, -0.3F);
			}
			case Phantom phantom -> yOffset = phantom.getEyeHeight();
			case Piglin piglin -> yOffset = piglin.getBbHeight() * 0.92F;
			case Ravager ignored -> yOffset = 2.1F;
			case SkeletonHorse ignored -> yOffset -= 0.1875F;
			case Sniffer ignored -> yOffset = 1.8F;
			case Spider spider -> yOffset = spider.getBbHeight() * 0.5F;
			case Strider strider -> {
				float speed = Math.min(0.25F, strider.walkAnimation.speed());
				float position = strider.walkAnimation.position();
				yOffset = strider.getBbHeight() - 0.19F + 0.12F * Mth.cos(position * 1.5F) * 2.0F * speed;
			}
			case Zoglin zoglin -> yOffset = zoglin.getBbHeight() - (zoglin.isBaby() ? 0.2F : 0.15F);
			case AbstractChestedHorse ignored -> yOffset -= 0.25F;
			case AbstractMinecart ignored -> yOffset = 0.0F;
			default -> {
			}
		}
		if (vehicle instanceof LegacyHorseStance horse) {
			float stand = horse.rikka$standAnimationO();
			if (stand > 0.0F) {
				return new Vec3(0.0, yOffset + 0.15F * stand, -0.7F * stand);
			}
		}
		return new Vec3(0.0, yOffset, 0.0);
	}

	public static double heightOffset(Entity passenger) {
		return switch (passenger) {
			case Allay ignored -> ServerVersion.atMost(ProtocolVersion.v1_19_1) ? 0.0 : 0.4;
			case Vex ignored -> ServerVersion.atMost(ProtocolVersion.v1_19_1) ? 0.0 : 0.4;
			case ArmorStand stand -> stand.isMarker() ? 0.0 : 0.1;
			case Endermite ignored -> 0.1;
			case Shulker shulker -> shulkerHeightOffset(shulker);
			case Silverfish ignored -> 0.1;
			case ZombifiedPiglin piglin -> piglin.isBaby() ? -0.05 : -0.45;
			case Zombie zombie -> zombie.isBaby() ? 0.0 : -0.45;
			case Animal ignored -> 0.14;
			case PatrollingMonster ignored -> -0.45;
			case Player ignored -> -0.35;
			case AbstractPiglin piglin -> piglin.isBaby() ? -0.05 : -0.45;
			case AbstractSkeleton ignored -> -0.6;
			default -> 0.0;
		};
	}

	private static double shulkerHeightOffset(Shulker shulker) {
		Entity vehicle = shulker.getVehicle();
		if (vehicle == null || !(vehicle instanceof Boat) && vehicle.getType() != EntityTypes.MINECART) {
			return 0.0;
		}
		return 0.1875 - mountedOffset(vehicle, null).y;
	}

	private static Vec3 camelOffset(Camel camel, @Nullable Entity passenger) {
		if (!camel.hasPassenger(passenger)) {
			return Vec3.ZERO;
		}
		boolean front = camel.getPassengers().indexOf(passenger) == 0;
		double yOffset;
		if (camel.isRemoved()) {
			yOffset = REMOVED_SEAT_HEIGHT;
		} else {
			float scale = camel.getAgeScale();
			double standing = camel.getDimensions(camel.isCamelSitting() ? Pose.SITTING : Pose.STANDING).height() - (camel.isBaby() ? 0.35F : 0.6F);
			EntityDimensions anchor = EntityDimensions.fixed(0.0F, (float) (0.375F * scale + standing));
			yOffset = ((LegacyCamelAnchor) camel).rikka$bodyAnchorYOffset(front, anchor, scale);
		}
		double zOffset = 0.5F;
		if (camel.getPassengers().size() > 1) {
			if (!front) {
				zOffset = -0.7F;
			}
			if (passenger instanceof Animal) {
				zOffset += 0.2F;
			}
		}
		return new Vec3(0.0, yOffset, zOffset);
	}
}
