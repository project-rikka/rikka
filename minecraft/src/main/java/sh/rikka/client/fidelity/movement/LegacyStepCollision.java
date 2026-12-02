package sh.rikka.client.fidelity.movement;

import com.google.common.collect.ImmutableList;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.List;
import net.minecraft.core.Direction;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.VoxelShape;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyStepCollision {
	public static final ImmutableList<Direction.Axis> VERTICAL_FIRST_AXIS_ORDER = ImmutableList.of(Direction.Axis.Y, Direction.Axis.X, Direction.Axis.Z);

	private static final float STEP_BLOCKING_EYE_DROP = 0.05F;

	private LegacyStepCollision() {
	}

	public static Vec3 collide(Entity entity, Vec3 movement) {
		AABB box = entity.getBoundingBox();
		Level level = entity.level();
		List<VoxelShape> entityColliders = level.getEntityCollisions(entity, box.expandTowards(movement));
		Vec3 collided = movement.lengthSqr() == 0.0 ? movement : Entity.collideBoundingBox(entity, movement, box, level, entityColliders);
		boolean xCollision = movement.x != collided.x;
		boolean yCollision = movement.y != collided.y;
		boolean zCollision = movement.z != collided.z;
		boolean mayTouchGround = entity.onGround() || yCollision && movement.y < 0.0;
		float stepHeight = entity.maxUpStep();
		if (stepHeight <= 0.0F || !mayTouchGround || !xCollision && !zCollision) {
			return collided;
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			return steppedBefore1_8(entity, movement, collided, stepHeight, box, level, entityColliders);
		}
		Vec3 stepped = Entity.collideBoundingBox(entity, new Vec3(movement.x, stepHeight, movement.z), box, level, entityColliders);
		Vec3 rise = Entity.collideBoundingBox(entity, new Vec3(0.0, stepHeight, 0.0), box.expandTowards(movement.x, 0.0, movement.z), level, entityColliders);
		if (rise.y < stepHeight) {
			Vec3 risenStep = Entity.collideBoundingBox(entity, new Vec3(movement.x, 0.0, movement.z), box.move(rise), level, entityColliders).add(rise);
			if (risenStep.horizontalDistanceSqr() > stepped.horizontalDistanceSqr()) {
				stepped = risenStep;
			}
		}
		if (stepped.horizontalDistanceSqr() <= collided.horizontalDistanceSqr()) {
			return collided;
		}
		double settle = -stepped.y + (ServerVersion.atMost(ProtocolVersion.v1_13_2) ? 0.0 : movement.y);
		return stepped.add(Entity.collideBoundingBox(entity, new Vec3(0.0, settle, 0.0), box.move(stepped), level, entityColliders));
	}

	private static Vec3 steppedBefore1_8(
		Entity entity,
		Vec3 movement,
		Vec3 collided,
		float stepHeight,
		AABB box,
		Level level,
		List<VoxelShape> entityColliders
	) {
		boolean sneakingAtEdge = entity instanceof Player && entity.onGround() && entity.isShiftKeyDown();
		float eyeDrop = entity instanceof LegacyEyeDrop legacy ? legacy.rikka$eyeDrop() : 0.0F;
		if (!sneakingAtEdge && eyeDrop >= STEP_BLOCKING_EYE_DROP) {
			return collided;
		}
		Vec3 risen = Entity.collideBoundingBox(entity, new Vec3(movement.x, stepHeight, movement.z), box, level, entityColliders);
		Vec3 stepped = risen.add(Entity.collideBoundingBox(entity, new Vec3(0.0, -stepHeight, 0.0), box.move(risen), level, entityColliders));
		return collided.horizontalDistanceSqr() >= stepped.horizontalDistanceSqr() ? collided : stepped;
	}
}
