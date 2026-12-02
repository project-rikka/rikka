package sh.rikka.client.mixin.fidelity.collision;

import net.minecraft.core.BlockPos;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.shapes.CollisionContext;
import net.minecraft.world.phys.shapes.VoxelShape;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.collision.LegacyShapes;

@Mixin(BlockBehaviour.BlockStateBase.class)
abstract class BlockStateBaseMixin {
	@Shadow
	protected abstract BlockState asState();

	@Inject(
		method = "getShape(Lnet/minecraft/world/level/BlockGetter;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/phys/shapes/CollisionContext;)Lnet/minecraft/world/phys/shapes/VoxelShape;",
		at = @At("HEAD"),
		cancellable = true
	)
	private void rikka$legacyOutline(BlockGetter level, BlockPos pos, CollisionContext context, CallbackInfoReturnable<VoxelShape> cir) {
		VoxelShape shape = LegacyShapes.outline(this.asState(), level, pos, context);
		if (shape != null) {
			cir.setReturnValue(shape);
		}
	}

	@Inject(
		method = "getCollisionShape(Lnet/minecraft/world/level/BlockGetter;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/phys/shapes/CollisionContext;)Lnet/minecraft/world/phys/shapes/VoxelShape;",
		at = @At("HEAD"),
		cancellable = true
	)
	private void rikka$legacyCollision(BlockGetter level, BlockPos pos, CollisionContext context, CallbackInfoReturnable<VoxelShape> cir) {
		VoxelShape shape = LegacyShapes.collision(this.asState(), level, pos, context);
		if (shape != null) {
			cir.setReturnValue(shape);
		}
	}

	@Inject(
		method = "getCollisionShape(Lnet/minecraft/world/level/BlockGetter;Lnet/minecraft/core/BlockPos;)Lnet/minecraft/world/phys/shapes/VoxelShape;",
		at = @At("HEAD"),
		cancellable = true
	)
	private void rikka$legacyCachedCollision(BlockGetter level, BlockPos pos, CallbackInfoReturnable<VoxelShape> cir) {
		VoxelShape shape = LegacyShapes.collision(this.asState(), level, pos, CollisionContext.empty());
		if (shape != null) {
			cir.setReturnValue(shape);
		}
	}

	@Inject(
		method = "getVisualShape(Lnet/minecraft/world/level/BlockGetter;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/phys/shapes/CollisionContext;)Lnet/minecraft/world/phys/shapes/VoxelShape;",
		at = @At("HEAD"),
		cancellable = true
	)
	private void rikka$legacyVisual(BlockGetter level, BlockPos pos, CollisionContext context, CallbackInfoReturnable<VoxelShape> cir) {
		VoxelShape shape = LegacyShapes.visual(this.asState());
		if (shape != null) {
			cir.setReturnValue(shape);
		}
	}

	@Inject(
		method = "getBlockSupportShape(Lnet/minecraft/world/level/BlockGetter;Lnet/minecraft/core/BlockPos;)Lnet/minecraft/world/phys/shapes/VoxelShape;",
		at = @At("HEAD"),
		cancellable = true
	)
	private void rikka$legacySupport(BlockGetter level, BlockPos pos, CallbackInfoReturnable<VoxelShape> cir) {
		VoxelShape shape = LegacyShapes.support(this.asState());
		if (shape != null) {
			cir.setReturnValue(shape);
		}
	}

	@Inject(method = "isCollisionShapeFullBlock(Lnet/minecraft/world/level/BlockGetter;Lnet/minecraft/core/BlockPos;)Z", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyFullBlock(BlockGetter level, BlockPos pos, CallbackInfoReturnable<Boolean> cir) {
		VoxelShape shape = LegacyShapes.collision(this.asState());
		if (shape != null) {
			cir.setReturnValue(Block.isShapeFullBlock(shape));
		}
	}

	@Inject(method = "hasLargeCollisionShape()Z", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyLargeCollision(CallbackInfoReturnable<Boolean> cir) {
		VoxelShape shape = LegacyShapes.collision(this.asState());
		if (shape != null) {
			cir.setReturnValue(LegacyShapes.extendsBeyondBlock(shape));
		}
	}
}
