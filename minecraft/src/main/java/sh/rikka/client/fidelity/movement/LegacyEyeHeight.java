package sh.rikka.client.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.Entity;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyEyeHeight {
	private static final float STANDING_EYE = 1.62F;
	private static final float SNEAK_DROP = 0.08F;
	private static final float SLEEPING_EYE = 0.2F;
	private static final float LOW_EYE = 0.4F;
	private static final float SNEAKING_HEIGHT = 1.65F;
	private static final float LOW_HEIGHT = 0.6F;

	private LegacyEyeHeight() {
	}

	public static boolean appliesTo(Entity entity) {
		return entity instanceof LocalPlayer
			&& (ServerVersion.atMost(ProtocolVersion.v1_7_6) || ServerVersion.between(ProtocolVersion.v1_9, ProtocolVersion.v1_13_2));
	}

	public static float of(Entity entity, float current) {
		if (ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			return current - eyeDrop(entity);
		}
		LocalPlayer player = (LocalPlayer) entity;
		if (player.isSleeping()) {
			return SLEEPING_EYE;
		}
		float height = player.getBbHeight();
		boolean sneaking = player.isShiftKeyDown() || height == SNEAKING_HEIGHT;
		boolean low = player.isFallFlying() || height == LOW_HEIGHT;
		if (ServerVersion.atLeast(ProtocolVersion.v1_13)) {
			if (low || player.isSwimming()) {
				return LOW_EYE;
			}
			return sneaking ? STANDING_EYE - SNEAK_DROP : STANDING_EYE;
		}
		if (sneaking) {
			return STANDING_EYE - SNEAK_DROP;
		}
		return low ? LOW_EYE : STANDING_EYE;
	}

	public static double eyeY(Entity entity, double feetY, float current) {
		if (ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			return feetY + current - eyeDrop(entity);
		}
		return feetY + of(entity, current);
	}

	public static double eyeY(Entity entity, double feetY, float current, float partialTicks) {
		if (ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			return feetY + current - (entity instanceof LegacyEyeDrop legacy ? legacy.rikka$eyeDrop(partialTicks) : 0.0F);
		}
		return feetY + of(entity, current);
	}

	private static float eyeDrop(Entity entity) {
		return entity instanceof LegacyEyeDrop legacy ? legacy.rikka$eyeDrop() : 0.0F;
	}
}
