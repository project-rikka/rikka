package sh.rikka.client.fidelity.combat;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.phys.Vec3;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyViewRotation {
	private static final float DEGREES_TO_RADIANS = (float) (Math.PI / 180.0);
	private static final float HALF_TURN = (float) Math.PI;
	private static final float WHOLE_TICK = 1.0F;

	private LegacyViewRotation() {
	}

	public static boolean applies() {
		return ServerVersion.atMost(ProtocolVersion.v1_21_11);
	}

	public static boolean overridesLocalView() {
		return ServerVersion.between(ProtocolVersion.v1_13, ProtocolVersion.v1_21_11);
	}

	public static float pitch(Entity entity, float partialTicks) {
		if (entity instanceof LocalPlayer && ServerVersion.atLeast(ProtocolVersion.v1_11)) {
			return entity.getXRot();
		}
		return partialTicks == WHOLE_TICK ? entity.getXRot() : entity.xRotO + (entity.getXRot() - entity.xRotO) * partialTicks;
	}

	public static float yaw(Entity entity, float partialTicks) {
		if (entity instanceof LocalPlayer && ServerVersion.atLeast(ProtocolVersion.v1_11) && (ServerVersion.atMost(ProtocolVersion.v1_12_2) || !entity.isPassenger())) {
			return entity.getYRot();
		}
		if (entity instanceof LivingEntity living && ServerVersion.newerThan(ProtocolVersion.v1_7_6)) {
			return partialTicks == WHOLE_TICK ? living.yHeadRot : interpolate(partialTicks, living.yHeadRotO, living.yHeadRot);
		}
		return partialTicks == WHOLE_TICK ? entity.getYRot() : interpolate(partialTicks, entity.yRotO, entity.getYRot());
	}

	public static Vec3 direction(float pitch, float yaw) {
		if (ServerVersion.atLeast(ProtocolVersion.v1_13)) {
			return Entity.calculateViewVector(pitch, yaw);
		}
		float yawCos = Mth.cos(-yaw * DEGREES_TO_RADIANS - HALF_TURN);
		float yawSin = Mth.sin(-yaw * DEGREES_TO_RADIANS - HALF_TURN);
		float pitchCos = -Mth.cos(-pitch * DEGREES_TO_RADIANS);
		float pitchSin = Mth.sin(-pitch * DEGREES_TO_RADIANS);
		return new Vec3(yawSin * pitchCos, pitchSin, yawCos * pitchCos);
	}

	private static float interpolate(float partialTicks, float previous, float current) {
		return ServerVersion.atMost(ProtocolVersion.v1_21) ? previous + (current - previous) * partialTicks : Mth.rotLerp(partialTicks, previous, current);
	}
}
