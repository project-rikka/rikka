package sh.rikka.client.mixin.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.world.level.block.BedBlock;
import net.minecraft.world.level.block.HorizontalDirectionalBlock;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(BedBlock.class)
abstract class BedBlockMixin extends HorizontalDirectionalBlock {
	@Unique
	private static final float NO_BOUNCE = 0.0F;
	@Unique
	private static final float BOUNCE_1_12 = 0.66F;

	private BedBlockMixin(Properties properties) {
		super(properties);
	}

	@Override
	public float getBounceRestitution() {
		if (ServerVersion.atMost(ProtocolVersion.v1_11_1)) {
			return NO_BOUNCE;
		}
		if (ServerVersion.atMost(ProtocolVersion.v26_1)) {
			return BOUNCE_1_12;
		}
		return super.getBounceRestitution();
	}
}
