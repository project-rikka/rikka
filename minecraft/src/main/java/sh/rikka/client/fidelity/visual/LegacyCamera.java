package sh.rikka.client.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.Entity;
import sh.rikka.client.fidelity.combat.LegacyViewRotation;
import sh.rikka.client.fidelity.movement.LegacyEyeDrop;
import sh.rikka.client.mods.animation.AnimationHooks;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyCamera {
	private static final float LEGACY_SLEEPING_LIFT = 0.3F;

	private LegacyCamera() {
	}

	public static float pitch(Entity entity, float partialTicks, float vanilla) {
		if (!LegacyViewRotation.applies()) {
			return vanilla;
		}
		return LegacyViewRotation.cameraPitch(entity, partialTicks);
	}

	public static float yaw(Entity entity, float partialTicks, float vanilla) {
		if (!LegacyViewRotation.applies()) {
			return vanilla;
		}
		return LegacyViewRotation.cameraYaw(entity, partialTicks);
	}

	public static float sleepingLift(float vanilla) {
		return ServerVersion.atMost(ProtocolVersion.v26_1) ? LEGACY_SLEEPING_LIFT : vanilla;
	}

	public static float eyeHeight(Entity entity, float partialTicks, float smoothed) {
		if (ServerVersion.newerThan(ProtocolVersion.v1_12_2) || AnimationHooks.animatesSneakCamera()) {
			return smoothed;
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_7_6) && entity instanceof LegacyEyeDrop eye) {
			return entity.getEyeHeight() + eye.rikka$eyeDrop() - eye.rikka$eyeDrop(partialTicks);
		}
		return entity.getEyeHeight();
	}
}
