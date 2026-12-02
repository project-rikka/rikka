package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.expression.Definition;
import com.llamalad7.mixinextras.expression.Expression;
import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.MoverType;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.player.Abilities;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.LeavesBlock;
import net.minecraft.world.level.block.ShulkerBoxBlock;
import net.minecraft.world.level.block.StainedGlassBlock;
import net.minecraft.world.level.block.piston.MovingPistonBlock;
import net.minecraft.world.level.block.piston.PistonBaseBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.AABB;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Player.class)
abstract class PlayerMixin extends LivingEntity {
	@Unique
	private static final float LEGACY_EDGE_DROP = 1.0F;
	@Unique
	private static final double CURRENT_EDGE_MARGIN = 1.0E-5F;

	@Shadow
	@Final
	private Abilities abilities;

	@Unique
	private boolean rikka$sprintingAtSpeedUpdate;

	protected PlayerMixin(EntityType<? extends LivingEntity> type, Level level) {
		super(type, level);
	}

	@WrapOperation(method = "maybeBackOffFromEdge", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;maxUpStep()F"))
	private float rikka$legacyEdgeDrop(Player player, Operation<Float> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_10) ? LEGACY_EDGE_DROP : original.call(player);
	}

	@Definition(id = "y", field = "Lnet/minecraft/world/phys/Vec3;y:D")
	@Expression("?.y > 0.0")
	@ModifyExpressionValue(method = "maybeBackOffFromEdge", at = @At("MIXINEXTRAS:EXPRESSION"))
	private boolean rikka$legacyEdgeWhileRising(boolean rising) {
		return rising && ServerVersion.newerThan(ProtocolVersion.v1_20_3);
	}

	@ModifyExpressionValue(method = "maybeBackOffFromEdge", at = @At(value = "FIELD", target = "Lnet/minecraft/world/entity/player/Abilities;flying:Z", opcode = Opcodes.GETFIELD))
	private boolean rikka$legacyEdgeWhileFlying(boolean flying) {
		return flying && ServerVersion.newerThan(ProtocolVersion.v1_16_1);
	}

	@Inject(method = "isAboveGround", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyAboveGround(float maxDownStep, CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_16_1)) {
			callback.setReturnValue(this.onGround());
		}
	}

	@Inject(method = "canFallAtLeast", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyEdgeProbe(double deltaX, double deltaZ, double minHeight, CallbackInfoReturnable<Boolean> callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_21_4)) {
			return;
		}
		AABB box = this.getBoundingBox();
		if (ServerVersion.atMost(ProtocolVersion.v1_20_3)) {
			callback.setReturnValue(this.level().noCollision(this, box.move(deltaX, -minHeight, deltaZ)));
			return;
		}
		callback.setReturnValue(
			this.level()
				.noCollision(
					this,
					new AABB(box.minX + deltaX, box.minY - minHeight - CURRENT_EDGE_MARGIN, box.minZ + deltaZ, box.maxX + deltaX, box.minY, box.maxZ + deltaZ)
				)
		);
	}

	@WrapOperation(
		method = "freeAt",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/block/state/BlockState;isSuffocating(Lnet/minecraft/world/level/BlockGetter;Lnet/minecraft/core/BlockPos;)Z")
	)
	private boolean rikka$legacyFreeSpace(BlockState state, BlockGetter level, BlockPos pos, Operation<Boolean> original) {
		if (ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return state.isRedstoneConductor(level, pos);
		}
		return ServerVersion.atMost(ProtocolVersion.v1_14_4) ? rikka$blocksView1_14(state, level, pos) : original.call(state, level, pos);
	}

	@Unique
	private static boolean rikka$blocksView1_14(BlockState state, BlockGetter level, BlockPos pos) {
		Block block = state.getBlock();
		if (block instanceof ShulkerBoxBlock) {
			return true;
		}
		if (block instanceof LeavesBlock || block instanceof StainedGlassBlock || block == Blocks.GLASS || block instanceof MovingPistonBlock) {
			return false;
		}
		if (block instanceof PistonBaseBlock) {
			return !state.getValue(PistonBaseBlock.EXTENDED);
		}
		return state.isCollisionShapeFullBlock(level, pos);
	}

	@WrapOperation(method = "tryToStartFallFlying", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;isInLiquid()Z"))
	private boolean rikka$legacyGlideOnlyBlockedByWater(Player player, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v26_2) ? player.isInWater() : original.call(player);
	}

	@Inject(method = "updatePlayerPose", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyPose(CallbackInfo callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return;
		}
		Pose pose;
		if (this.isFallFlying()) {
			pose = Pose.FALL_FLYING;
		} else if (this.isSleeping()) {
			pose = Pose.SLEEPING;
		} else if (this.isSwimming()) {
			pose = Pose.SWIMMING;
		} else if (this.isAutoSpinAttack()) {
			pose = Pose.SPIN_ATTACK;
		} else if (this.isShiftKeyDown()) {
			pose = Pose.CROUCHING;
		} else {
			pose = Pose.STANDING;
		}
		if (!this.rikka$resizeBlocked(pose)) {
			this.setPose(pose);
		}
		callback.cancel();
	}

	@Unique
	private boolean rikka$resizeBlocked(Pose pose) {
		if (!ServerVersion.atLeast(ProtocolVersion.v1_9) || pose == this.getPose()) {
			return false;
		}
		EntityDimensions target = this.getDimensions(pose);
		EntityDimensions current = this.getDimensions(this.getPose());
		if (target.width() == current.width() && target.height() == current.height()) {
			return false;
		}
		AABB box = this.getBoundingBox();
		AABB resized = new AABB(box.minX, box.minY, box.minZ, box.minX + target.width(), box.minY + target.height(), box.minZ + target.width());
		return !this.level().noBlockCollision(null, resized);
	}

	@ModifyExpressionValue(
		method = "maybeBackOffFromEdge",
		at = @At(value = "FIELD", target = "Lnet/minecraft/world/entity/MoverType;PLAYER:Lnet/minecraft/world/entity/MoverType;", opcode = Opcodes.GETSTATIC)
	)
	private MoverType rikka$legacyEdgeForEveryMover(MoverType player, @Local(argsOnly = true) MoverType moverType) {
		return ServerVersion.atMost(ProtocolVersion.v1_10) ? moverType : player;
	}

	@Inject(method = "tryToStartFallFlying", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyGlideRequest(CallbackInfoReturnable<Boolean> callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_14_4)) {
			return;
		}
		ItemStack chest = this.getItemBySlot(EquipmentSlot.CHEST);
		callback.setReturnValue(
			!this.onGround()
				&& this.getDeltaMovement().y < 0.0
				&& !this.isFallFlying()
				&& !this.abilities.flying
				&& chest.is(Items.ELYTRA)
				&& LivingEntity.canGlideUsing(chest, EquipmentSlot.CHEST)
		);
	}

	@WrapOperation(method = "canPlayerFitWithinBlocksAndEntitiesWhen", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/phys/AABB;deflate(D)Lnet/minecraft/world/phys/AABB;"))
	private AABB rikka$legacyPoseFit(AABB box, double margin, Operation<AABB> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_15_2) ? box : original.call(box, margin);
	}

	@Inject(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;setSpeed(F)V"))
	private void rikka$rememberSprintForAirSpeed(CallbackInfo callback) {
		this.rikka$sprintingAtSpeedUpdate = this.isSprinting();
	}

	@WrapOperation(method = "getFlyingSpeed", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;isSprinting()Z", ordinal = 0))
	private boolean rikka$legacyCreativeFlightSprint(Player player, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_7_6) && original.call(player);
	}

	@WrapOperation(method = "getFlyingSpeed", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;isSprinting()Z", ordinal = 1))
	private boolean rikka$legacyAirSprint(Player player, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_19_3) ? this.rikka$sprintingAtSpeedUpdate : original.call(player);
	}

	@WrapOperation(method = "getMaxHeadRotationRelativeToBody", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Player;isBlocking()Z"))
	private boolean rikka$legacyBlockingHeadRotation(Player player, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_20_2) && original.call(player);
	}

	@Inject(method = "onClimbable", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyClimbWhileFlying(CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_2)) {
			callback.setReturnValue(super.onClimbable());
		}
	}
}
