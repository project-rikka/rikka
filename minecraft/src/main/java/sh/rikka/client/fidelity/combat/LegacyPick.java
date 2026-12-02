package sh.rikka.client.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntitySelector;
import net.minecraft.world.entity.projectile.ProjectileUtil;
import net.minecraft.world.level.GameType;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.EntityHitResult;
import net.minecraft.world.phys.HitResult;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.CollisionContext;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyPick {
	private static final double SURVIVAL_BLOCK_REACH = 4.5;
	private static final double CREATIVE_BLOCK_REACH = 5.0;
	private static final double SURVIVAL_ENTITY_REACH = 3.0;
	private static final double SURVIVAL_ENTITY_REACH_SQUARED = SURVIVAL_ENTITY_REACH * SURVIVAL_ENTITY_REACH;
	private static final double CREATIVE_ENTITY_REACH = 6.0;
	private static final double SEARCH_MARGIN = 1.0;
	private static final float DEGREES_TO_RADIANS = (float) (Math.PI / 180.0);
	private static final float HALF_TURN = (float) Math.PI;
	private static final float WHOLE_TICK = 1.0F;

	private LegacyPick() {
	}

	public static boolean applies() {
		return ServerVersion.atMost(ProtocolVersion.v1_20_3);
	}

	public static HitResult pick(Entity camera, float partialTicks, GameType mode) {
		boolean creative = mode == GameType.CREATIVE;
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? pickAlongVoxels(camera, partialTicks, creative) : pickByClip(camera, partialTicks, creative);
	}

	private static HitResult pickAlongVoxels(Entity camera, float partialTicks, boolean creative) {
		boolean upTo17 = ServerVersion.atMost(ProtocolVersion.v1_7_6);
		boolean upTo18 = ServerVersion.atMost(ProtocolVersion.v1_8);
		double blockReach = creative ? CREATIVE_BLOCK_REACH : SURVIVAL_BLOCK_REACH;
		Vec3 eye = eyePosition(camera, partialTicks);
		Vec3 blockEnd = ahead(eye, look(camera, partialTicks), blockReach);
		BlockHitResult block = LegacyRayTrace.traceBlocks(camera.level(), CollisionContext.of(camera), eye, blockEnd);
		double entityReach = creative ? CREATIVE_ENTITY_REACH : upTo17 ? Math.min(blockReach, SURVIVAL_ENTITY_REACH) : blockReach;
		boolean limitedToSurvivalReach = !creative && !upTo17 && blockReach > SURVIVAL_ENTITY_REACH;
		double blockDistance = block == null ? entityReach : block.getLocation().distanceTo(eye);
		Vec3 entityLook = upTo18 ? look(camera, partialTicks) : look(camera, WHOLE_TICK);
		Vec3 entityEnd = ahead(eye, entityLook, entityReach);
		AABB search = camera.getBoundingBox()
			.expandTowards(entityLook.x * entityReach, entityLook.y * entityReach, entityLook.z * entityReach)
			.inflate(SEARCH_MARGIN);
		Entity pointed = null;
		Vec3 pointedAt = null;
		double nearest = blockDistance;
		for (Entity entity : camera.level().getEntities(camera, search, EntitySelector.CAN_BE_PICKED)) {
			AABB bounds = entity.getBoundingBox().inflate(entity.getPickRadius());
			Vec3 intercept = LegacyRayTrace.clip(bounds, eye, entityEnd);
			if (LegacyRayTrace.contains(bounds, eye)) {
				if (nearest >= 0.0) {
					pointed = entity;
					pointedAt = intercept == null ? eye : intercept;
					nearest = 0.0;
				}
			} else if (intercept != null) {
				double distance = eye.distanceTo(intercept);
				if (distance < nearest || nearest == 0.0) {
					if (isMount(camera, entity, upTo18)) {
						if (nearest == 0.0) {
							pointed = entity;
							pointedAt = intercept;
						}
					} else {
						pointed = entity;
						pointedAt = intercept;
						nearest = distance;
					}
				}
			}
		}
		if (pointed != null && limitedToSurvivalReach && eye.distanceTo(pointedAt) > SURVIVAL_ENTITY_REACH) {
			return miss(eye, pointedAt);
		}
		if (pointed != null && (nearest < blockDistance || block == null)) {
			return new EntityHitResult(pointed, pointedAt);
		}
		return block == null ? miss(eye, blockEnd) : block;
	}

	private static HitResult pickByClip(Entity camera, float partialTicks, boolean creative) {
		double blockReach = creative ? CREATIVE_BLOCK_REACH : SURVIVAL_BLOCK_REACH;
		HitResult block = camera.pick(blockReach, partialTicks, false);
		Vec3 eye = camera.getEyePosition(partialTicks);
		double entityReach = creative ? CREATIVE_ENTITY_REACH : blockReach;
		boolean limitedToSurvivalReach = !creative && blockReach > SURVIVAL_ENTITY_REACH;
		double blockDistanceSquared = block.getLocation().distanceToSqr(eye);
		Vec3 entityLook = camera.getViewVector(WHOLE_TICK);
		AABB search = camera.getBoundingBox().expandTowards(entityLook.scale(entityReach)).inflate(SEARCH_MARGIN);
		EntityHitResult entity = ProjectileUtil.getEntityHitResult(
			camera, eye, ahead(eye, entityLook, entityReach), search, EntitySelector.CAN_BE_PICKED, blockDistanceSquared
		);
		if (entity == null) {
			return block;
		}
		double distanceSquared = eye.distanceToSqr(entity.getLocation());
		if (limitedToSurvivalReach && distanceSquared > SURVIVAL_ENTITY_REACH_SQUARED) {
			return miss(eye, entity.getLocation());
		}
		return distanceSquared < blockDistanceSquared ? entity : block;
	}

	private static boolean isMount(Entity camera, Entity entity, boolean directVehicleOnly) {
		return directVehicleOnly ? entity == camera.getVehicle() : entity.getRootVehicle() == camera.getRootVehicle();
	}

	private static Vec3 eyePosition(Entity camera, float partialTicks) {
		if (partialTicks == WHOLE_TICK) {
			return new Vec3(camera.getX(), camera.getY() + camera.getEyeHeight(), camera.getZ());
		}
		return new Vec3(
			camera.xo + (camera.getX() - camera.xo) * partialTicks,
			camera.yo + (camera.getY() - camera.yo) * partialTicks + camera.getEyeHeight(),
			camera.zo + (camera.getZ() - camera.zo) * partialTicks
		);
	}

	private static Vec3 look(Entity camera, float partialTicks) {
		float pitch = partialTicks == WHOLE_TICK ? camera.getXRot() : camera.xRotO + (camera.getXRot() - camera.xRotO) * partialTicks;
		float yaw = partialTicks == WHOLE_TICK ? camera.getYRot() : camera.yRotO + (camera.getYRot() - camera.yRotO) * partialTicks;
		float yawCos = Mth.cos(-yaw * DEGREES_TO_RADIANS - HALF_TURN);
		float yawSin = Mth.sin(-yaw * DEGREES_TO_RADIANS - HALF_TURN);
		float pitchCos = -Mth.cos(-pitch * DEGREES_TO_RADIANS);
		float pitchSin = Mth.sin(-pitch * DEGREES_TO_RADIANS);
		return new Vec3(yawSin * pitchCos, pitchSin, yawCos * pitchCos);
	}

	private static Vec3 ahead(Vec3 eye, Vec3 look, double distance) {
		return eye.add(look.x * distance, look.y * distance, look.z * distance);
	}

	private static BlockHitResult miss(Vec3 eye, Vec3 location) {
		Direction direction = Direction.getApproximateNearest(location.x - eye.x, location.y - eye.y, location.z - eye.z);
		return BlockHitResult.miss(location, direction, BlockPos.containing(location));
	}
}
