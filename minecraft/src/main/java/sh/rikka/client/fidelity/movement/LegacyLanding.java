package sh.rikka.client.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.level.block.BedBlock;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.SlimeBlock;
import net.minecraft.world.level.block.state.BlockState;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyLanding {
	private static final float BED_BOUNCE = 0.66F;
	private static final double NON_LIVING_BOUNCE = 0.8;
	private static final double SLIME_WALK_LIMIT = 0.1;
	private static final double SLIME_WALK_BASE = 0.4;
	private static final double SLIME_WALK_PER_SPEED = 0.2;

	private LegacyLanding() {
	}

	public static boolean appliesTo() {
		return ServerVersion.atMost(ProtocolVersion.v1_21_11);
	}

	public static boolean walksAfterLanding() {
		return ServerVersion.atMost(ProtocolVersion.v1_21);
	}

	public static double verticalMotion(Entity entity, BlockState landedOn, double motionY) {
		Block block = landedOn.getBlock();
		boolean slime = block instanceof SlimeBlock;
		boolean bed = block instanceof BedBlock && ServerVersion.atLeast(ProtocolVersion.v1_12);
		if (!slime && !bed || entity.isSuppressingBounce()) {
			return 0.0;
		}
		if (!(motionY < 0.0)) {
			return motionY;
		}
		double bounced = bed ? -motionY * BED_BOUNCE : -motionY;
		boolean damped = !(entity instanceof LivingEntity) && ServerVersion.atLeast(ProtocolVersion.v1_9);
		return damped ? bounced * NON_LIVING_BOUNCE : bounced;
	}

	public static void walkOn(Entity entity, BlockState walkedOn) {
		if (!(walkedOn.getBlock() instanceof SlimeBlock) || entity.isSteppingCarefully()) {
			return;
		}
		double absoluteY = Math.abs(entity.getDeltaMovement().y);
		if (absoluteY < SLIME_WALK_LIMIT) {
			double scale = SLIME_WALK_BASE + absoluteY * SLIME_WALK_PER_SPEED;
			entity.setDeltaMovement(entity.getDeltaMovement().multiply(scale, 1.0, scale));
		}
	}
}
