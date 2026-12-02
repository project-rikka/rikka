package sh.rikka.client.mixin.fidelity.collision;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.tags.BlockTags;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.FenceGateBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Entity.class)
abstract class EntityMixin {
	@Unique
	private static final float DEFAULT_SUPPORT_OFFSET = 1.0E-5F;
	@Unique
	private static final float LEGACY_SUPPORT_OFFSET = 0.2F;
	@Unique
	private static final double MOVEMENT_OFFSET_1_14 = 1.0;
	@Unique
	private static final double MOVEMENT_OFFSET_1_15 = 0.5000001;

	@Shadow
	public abstract Vec3 position();

	@Shadow
	public abstract Level level();

	@Shadow
	public abstract AABB getBoundingBox();

	@Inject(method = "getOnPos(F)Lnet/minecraft/core/BlockPos;", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyOnPos(float offset, CallbackInfoReturnable<BlockPos> cir) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_19_4)) {
			return;
		}
		Vec3 position = this.position();
		float depth = ServerVersion.atMost(ProtocolVersion.v1_18_2) && offset == DEFAULT_SUPPORT_OFFSET ? LEGACY_SUPPORT_OFFSET : offset;
		BlockPos pos = new BlockPos(Mth.floor(position.x), Mth.floor(position.y - depth), Mth.floor(position.z));
		if (this.level().getBlockState(pos).isAir()) {
			BlockPos below = pos.below();
			BlockState belowState = this.level().getBlockState(below);
			if (belowState.is(BlockTags.FENCES) || belowState.is(BlockTags.WALLS) || belowState.getBlock() instanceof FenceGateBlock) {
				cir.setReturnValue(below);
				return;
			}
		}
		cir.setReturnValue(pos);
	}

	@Inject(method = "getBlockPosBelowThatAffectsMyMovement", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyMovementPos(CallbackInfoReturnable<BlockPos> cir) {
		if (ServerVersion.atMost(ProtocolVersion.v1_19_4)) {
			Vec3 position = this.position();
			double offset = ServerVersion.atMost(ProtocolVersion.v1_14_4) ? MOVEMENT_OFFSET_1_14 : MOVEMENT_OFFSET_1_15;
			cir.setReturnValue(BlockPos.containing(position.x, this.getBoundingBox().minY - offset, position.z));
		}
	}
}
