package sh.rikka.client.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.Avatar;
import net.minecraft.world.entity.EntityAttachment;
import net.minecraft.world.entity.EntityAttachments;
import net.minecraft.world.entity.EntityDimensions;
import org.jspecify.annotations.Nullable;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyPlayerDimensions {
	private static final float WIDTH = 0.6F;
	private static final float STANDING_HEIGHT = 1.8F;
	private static final float SNEAKING_HEIGHT = 1.65F;
	private static final float STANDING_EYE_HEIGHT = 1.62F;
	private static final float SNEAKING_EYE_HEIGHT = 1.54F;
	private static final float FULL_HEIGHT_NAME_TAG = 1.55F;
	private static final float SHORT_NAME_TAG = 1.4F;

	private static final EntityDimensions SNEAKING_1_7 = crouching(STANDING_HEIGHT, STANDING_EYE_HEIGHT, FULL_HEIGHT_NAME_TAG);
	private static final EntityDimensions SNEAKING_1_8 = crouching(STANDING_HEIGHT, SNEAKING_EYE_HEIGHT, FULL_HEIGHT_NAME_TAG);
	private static final EntityDimensions SNEAKING_1_13 = crouching(SNEAKING_HEIGHT, SNEAKING_EYE_HEIGHT, SHORT_NAME_TAG);

	private LegacyPlayerDimensions() {
	}

	public static @Nullable EntityDimensions crouching() {
		if (ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			return SNEAKING_1_7;
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			return SNEAKING_1_8;
		}
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? SNEAKING_1_13 : null;
	}

	private static EntityDimensions crouching(float height, float eyeHeight, float nameTagHeight) {
		return EntityDimensions.scalable(WIDTH, height)
			.withEyeHeight(eyeHeight)
			.withAttachments(
				EntityAttachments.builder()
					.attach(EntityAttachment.VEHICLE, Avatar.DEFAULT_VEHICLE_ATTACHMENT)
					.attach(EntityAttachment.NAME_TAG, 0.0F, nameTagHeight, 0.0F)
			);
	}
}
