package sh.rikka.client.mixin.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.InsideBlockEffectApplier;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.SoulSandBlock;
import net.minecraft.world.level.block.state.BlockState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(SoulSandBlock.class)
abstract class SoulSandBlockMixin extends Block {
	@Unique
	private static final double LEGACY_HORIZONTAL_SLOWDOWN = 0.4;

	private SoulSandBlockMixin(Properties properties) {
		super(properties);
	}

	@Override
	protected void entityInside(BlockState state, Level level, BlockPos pos, Entity entity, InsideBlockEffectApplier effectApplier, boolean isPrecise) {
		if (ServerVersion.atMost(ProtocolVersion.v1_14_4)) {
			entity.setDeltaMovement(entity.getDeltaMovement().multiply(LEGACY_HORIZONTAL_SLOWDOWN, 1.0, LEGACY_HORIZONTAL_SLOWDOWN));
		} else {
			super.entityInside(state, level, pos, entity, effectApplier, isPrecise);
		}
	}

	@Override
	public float getSpeedFactor() {
		return ServerVersion.atMost(ProtocolVersion.v1_14_4) ? 1.0F : super.getSpeedFactor();
	}
}
