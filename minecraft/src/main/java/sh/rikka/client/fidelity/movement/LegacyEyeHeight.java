package sh.rikka.client.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.Entity;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyEyeHeight {
	private static final float SNEAK_DROP = 0.08F;
	public static final float STANDING_EYE = 1.62F;
	public static final float SNEAKING_EYE = STANDING_EYE - SNEAK_DROP;
	private static final float SLEEPING_EYE = 0.2F;
	private static final float LOW_EYE = 0.4F;
	private static final float LOW_HEIGHT = 0.6F;
	private static final float MATERIAL_EYE_ABOVE_VIEW_1_7 = 0.12F;
	private static final double PLACEMENT_EYE_HEIGHT_1_7 = 1.82;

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
		boolean sneaking = player.isShiftKeyDown() || height == LegacyPlayerDimensions.SNEAKING_HEIGHT;
		boolean low = player.isFallFlying() || height == LOW_HEIGHT;
		if (ServerVersion.atLeast(ProtocolVersion.v1_13)) {
			if (low || player.isSwimming()) {
				return LOW_EYE;
			}
			return sneaking ? SNEAKING_EYE : STANDING_EYE;
		}
		if (sneaking) {
			return SNEAKING_EYE;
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

	public static double materialEyeY(Entity entity) {
		return appliesTo(entity) && ServerVersion.atMost(ProtocolVersion.v1_7_6) ? entity.getEyeY() + MATERIAL_EYE_ABOVE_VIEW_1_7 : entity.getEyeY();
	}

	public static double placementEyeY(Entity entity) {
		return appliesTo(entity) && ServerVersion.atMost(ProtocolVersion.v1_7_6) ? entity.getEyeY() + PLACEMENT_EYE_HEIGHT_1_7 - STANDING_EYE : entity.getEyeY();
	}

	private static float eyeDrop(Entity entity) {
		return entity instanceof LegacyEyeDrop legacy ? legacy.rikka$eyeDrop() : 0.0F;
	}
}
