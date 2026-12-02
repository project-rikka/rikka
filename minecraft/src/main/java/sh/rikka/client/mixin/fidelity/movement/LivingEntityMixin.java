package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.Optional;
import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.core.Holder;
import net.minecraft.tags.FluidTags;
import net.minecraft.tags.TagKey;
import net.minecraft.util.Mth;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.item.component.SwingAnimation;
import net.minecraft.world.level.Level;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.block.AbstractBedBlock;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.phys.Vec3;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyVariable;
import org.spongepowered.asm.mixin.injection.Slice;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.movement.LegacyFluidCurrents;
import sh.rikka.client.fidelity.movement.LegacyRidingOffsets;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(LivingEntity.class)
abstract class LivingEntityMixin extends Entity {
	@Unique
	private static final double LEGACY_MOTION_CUTOFF = 0.005;
	@Unique
	private static final double LEGACY_WATER_SINK = 0.02;
	@Unique
	private static final float LEGACY_INPUT_DAMPING = 0.98F;
	@Unique
	private static final float LEGACY_AIR_DRAG = 0.91F;
	@Unique
	private static final float LEGACY_GROUND_ACCELERATION = 0.16277136F;
	@Unique
	private static final float SPRINT_JUMP_BOOST = 0.2F;
	@Unique
	private static final int CHUNK_SHIFT = 4;
	@Unique
	private static final float LEGACY_SLEEPING_WIDTH = 0.2F;

	@Shadow
	protected boolean jumping;

	@Shadow
	public float xxa;

	@Shadow
	public float zza;

	protected LivingEntityMixin(EntityType<?> type, Level level) {
		super(type, level);
	}

	@Shadow
	public abstract float getSpeed();

	@Shadow
	protected abstract float getFlyingSpeed();

	@Shadow
	protected abstract float getWaterSlowDown();

	@Shadow
	public abstract boolean hasEffect(Holder<MobEffect> effect);

	@Shadow
	public abstract float getJumpBoostPower();

	@Shadow
	public abstract Optional<BlockPos> getSleepingPos();

	@Shadow
	public abstract double getAttributeValue(Holder<Attribute> attribute);

	@Inject(method = "pushEntities", at = @At("HEAD"), cancellable = true)
	private void rikka$noLegacyPushing(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			callback.cancel();
		}
	}

	@Inject(method = "trapdoorUsableAsLadder", at = @At("HEAD"), cancellable = true)
	private void rikka$noLegacyTrapdoorLadder(CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			callback.setReturnValue(false);
		}
	}

	@ModifyExpressionValue(method = "aiStep", at = @At(value = "CONSTANT", args = "doubleValue=0.003"))
	private double rikka$legacyMotionCutoff(double cutoff) {
		return ServerVersion.atMost(ProtocolVersion.v1_8) ? LEGACY_MOTION_CUTOFF : cutoff;
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;is(Ljava/lang/Object;)Z"))
	private boolean rikka$perAxisMotionCutoff(LivingEntity entity, Object type, Operation<Boolean> original) {
		return !ServerVersion.atMost(ProtocolVersion.v1_21_4) && original.call(entity, type);
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;canSimulateMovement()Z", ordinal = 1))
	private boolean rikka$legacyClientMovement(LivingEntity entity, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_7_6) || original.call(entity);
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;isEffectiveAi()Z", ordinal = 1))
	private boolean rikka$legacyClientAi(LivingEntity entity, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_7_6) || original.call(entity);
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;resetFallDistance()V"))
	private void rikka$keepLevitationFallDistance(LivingEntity entity, Operation<Void> original) {
		if (ServerVersion.newerThan(ProtocolVersion.v1_12_2) || this.hasEffect(MobEffects.SLOW_FALLING)) {
			original.call(entity);
		}
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;getFluidHeight(Lnet/minecraft/tags/TagKey;)D"))
	private double rikka$legacyWaterJump(LivingEntity entity, TagKey<Fluid> fluid, Operation<Double> original) {
		if (fluid == FluidTags.WATER && ServerVersion.atMost(ProtocolVersion.v1_12_2) && this.isInWater()) {
			return 1.0;
		}
		return original.call(entity, fluid);
	}

	@Inject(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;isFallFlying()Z"))
	private void rikka$legacyInputDamping(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_4)) {
			this.xxa *= LEGACY_INPUT_DAMPING;
			this.zza *= LEGACY_INPUT_DAMPING;
		}
	}

	@WrapOperation(method = "travelInWater", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;isSprinting()Z", ordinal = 0))
	private boolean rikka$noLegacySwimSprint(LivingEntity entity, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_12_2) && original.call(entity);
	}

	@ModifyExpressionValue(method = "travelInWater", at = @At(value = "CONSTANT", args = "floatValue=0.9F"))
	private float rikka$legacySwimDrag(float drag) {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2) ? this.getWaterSlowDown() : drag;
	}

	@ModifyExpressionValue(
		method = "travelInWater",
		slice = @Slice(from = @At(value = "FIELD", target = "Lnet/minecraft/world/effect/MobEffects;DOLPHINS_GRACE:Lnet/minecraft/core/Holder;", opcode = Opcodes.GETSTATIC)),
		at = @At(value = "FIELD", target = "Lnet/minecraft/world/entity/LivingEntity;horizontalCollision:Z", ordinal = 0, opcode = Opcodes.GETFIELD)
	)
	private boolean rikka$noLegacyUnderwaterClimb(boolean horizontalCollision) {
		return horizontalCollision && ServerVersion.newerThan(ProtocolVersion.v1_13_2);
	}

	@Inject(method = "getFluidFallingAdjustedMovement", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyFluidSinking(double baseGravity, boolean isFalling, Vec3 movement, CallbackInfoReturnable<Vec3> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2) && !this.isNoGravity()) {
			callback.setReturnValue(new Vec3(movement.x, movement.y - LEGACY_WATER_SINK, movement.z));
		}
	}

	@ModifyVariable(method = "getFluidFallingAdjustedMovement", at = @At("HEAD"), argsOnly = true)
	private boolean rikka$noLegacyFallingAdjustment(boolean isFalling) {
		return isFalling && ServerVersion.newerThan(ProtocolVersion.v1_13_2);
	}

	@ModifyExpressionValue(
		method = "handleRelativeFrictionAndCalculateMovement",
		at = @At(value = "FIELD", target = "Lnet/minecraft/world/entity/LivingEntity;jumping:Z", opcode = Opcodes.GETFIELD)
	)
	private boolean rikka$noLegacyJumpClimbing(boolean jumping) {
		return jumping && ServerVersion.newerThan(ProtocolVersion.v1_13_2);
	}

	@ModifyExpressionValue(
		method = "handleRelativeFrictionAndCalculateMovement",
		at = @At(value = "FIELD", target = "Lnet/minecraft/world/entity/LivingEntity;wasInPowderSnow:Z", opcode = Opcodes.GETFIELD)
	)
	private boolean rikka$legacyPowderSnowClimbing(boolean wasInPowderSnow) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_4) ? this.getInBlockState().is(Blocks.POWDER_SNOW) : wasInPowderSnow;
	}

	@Inject(method = "getFrictionInfluencedSpeed", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyFrictionSpeed(float blockFriction, CallbackInfoReturnable<Float> callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return;
		}
		if (!this.onGround()) {
			callback.setReturnValue(this.getFlyingSpeed());
			return;
		}
		float drag = blockFriction * LEGACY_AIR_DRAG;
		callback.setReturnValue(this.getSpeed() * (LEGACY_GROUND_ACCELERATION / (drag * drag * drag)));
	}

	@ModifyExpressionValue(method = "getFrictionInfluencedSpeed", at = @At(value = "CONSTANT", args = "doubleValue=0.6"))
	private double rikka$frictionFormulaForEveryBlock(double threshold) {
		return ServerVersion.atMost(ProtocolVersion.v26_1) ? Double.MIN_VALUE : threshold;
	}

	@WrapOperation(method = "computeModifiedFriction", at = @At(value = "INVOKE", target = "Lnet/minecraft/util/Mth;clamp(FFF)F"))
	private static float rikka$unclampedFriction(float value, float min, float max, Operation<Float> original) {
		return ServerVersion.atMost(ProtocolVersion.v26_1) ? value : original.call(value, min, max);
	}

	@WrapOperation(method = "travelInAir", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/Level;hasChunkAt(Lnet/minecraft/core/BlockPos;)Z"))
	private boolean rikka$legacyLoadedCheck(Level level, BlockPos pos, Operation<Boolean> original) {
		boolean loaded = original.call(level, pos);
		if (!ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return loaded;
		}
		return loaded && level.getChunkSource().hasChunk(pos.getX() >> CHUNK_SHIFT, pos.getZ() >> CHUNK_SHIFT);
	}

	@WrapOperation(method = "canGlide", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;isPassenger()Z"))
	private boolean rikka$legacyGlideWhileRiding(LivingEntity entity, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_14_4) && original.call(entity);
	}

	@WrapOperation(method = "canGlide", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;hasEffect(Lnet/minecraft/core/Holder;)Z"))
	private boolean rikka$legacyGlideWhileLevitating(LivingEntity entity, Holder<MobEffect> effect, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_15_2) && original.call(entity, effect);
	}

	@WrapOperation(
		method = "drop",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;swing(Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/item/component/SwingAnimation;Z)Z")
	)
	private boolean rikka$noLegacyDropSwing(LivingEntity entity, InteractionHand hand, SwingAnimation animation, boolean send, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_15_2) && original.call(entity, hand, animation, send);
	}

	@WrapOperation(method = "isInShallowFluid", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;getFluidHeight(Lnet/minecraft/tags/TagKey;)D"))
	private double rikka$noLegacyShallowLava(LivingEntity entity, TagKey<Fluid> fluid, Operation<Double> original) {
		if (fluid == FluidTags.LAVA && ServerVersion.atMost(ProtocolVersion.v1_15_2)) {
			return Double.MAX_VALUE;
		}
		return original.call(entity, fluid);
	}

	@WrapOperation(method = "updateFallFlyingMovement", at = @At(value = "INVOKE", target = "Ljava/lang/Math;cos(D)D"))
	private double rikka$legacyGlideLift(double angle, Operation<Double> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_18) ? Mth.cos((float) angle) : original.call(angle);
	}

	@WrapOperation(method = "travelFallFlying", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;onClimbable()Z"))
	private boolean rikka$keepGlidingOnLadders(LivingEntity entity, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_21_4) && original.call(entity);
	}

	@WrapOperation(
		method = "getPassengerRidingPosition",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;getPassengerAttachmentPoint(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/world/entity/EntityDimensions;F)Lnet/minecraft/world/phys/Vec3;")
	)
	private Vec3 rikka$legacyPassengerSeat(LivingEntity vehicle, Entity passenger, EntityDimensions dimensions, float scale, Operation<Vec3> original) {
		if (ServerVersion.atMost(ProtocolVersion.v1_20)) {
			return LegacyRidingOffsets.mountedOffset(vehicle, passenger).yRot(-vehicle.getYRot() * (float) (Math.PI / 180.0));
		}
		return original.call(vehicle, passenger, dimensions, scale);
	}

	@WrapOperation(method = "jumpFromGround", at = @At(value = "INVOKE", target = "Ljava/lang/Math;max(DD)D"))
	private double rikka$legacyJumpVelocity(double jumpPower, double currentVelocity, Operation<Double> original) {
		if (ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return (float) this.getAttributeValue(Attributes.JUMP_STRENGTH) + (double) this.getJumpBoostPower();
		}
		return ServerVersion.atMost(ProtocolVersion.v1_21) ? jumpPower : original.call(jumpPower, currentVelocity);
	}

	@WrapOperation(method = "jumpFromGround", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;addDeltaMovement(Lnet/minecraft/world/phys/Vec3;)V"))
	private void rikka$legacySprintJumpBoost(LivingEntity entity, Vec3 boost, Operation<Void> original) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_20_3)) {
			original.call(entity, boost);
			return;
		}
		float angle = this.getYRot() * (float) (Math.PI / 180.0);
		original.call(entity, new Vec3(-Mth.sin(angle) * SPRINT_JUMP_BOOST, 0.0, Mth.cos(angle) * SPRINT_JUMP_BOOST));
	}

	@WrapOperation(method = "calculateFallDamage", at = @At(value = "INVOKE", target = "Lnet/minecraft/util/Mth;floor(D)I"))
	private int rikka$legacyFallDamageRounding(double damage, Operation<Integer> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_4) ? Mth.ceil(damage) : original.call(damage);
	}

	@ModifyExpressionValue(method = "calculateFallPower", at = @At(value = "CONSTANT", args = "doubleValue=1.0E-6"))
	private double rikka$noLegacyFallEpsilon(double epsilon) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_4) ? 0.0 : epsilon;
	}

	@WrapOperation(method = "checkFallDamage", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;updateFluidInteraction()Z"))
	private boolean rikka$legacyFallFluidUpdate(LivingEntity entity, Operation<Boolean> original) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_21_11)) {
			return original.call(entity);
		}
		((LegacyFluidCurrents) entity).rikka$withWaterCurrentOnly(() -> original.call(entity));
		return false;
	}

	@WrapOperation(method = "stopSleeping", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;setPos(DDD)V"))
	private void rikka$legacyWakeKeepsBoxCorner(LivingEntity entity, double x, double y, double z, Operation<Void> original) {
		if (!(entity instanceof Player) || !ServerVersion.atMost(ProtocolVersion.v1_13_2) || this.rikka$wokeInBed()) {
			original.call(entity, x, y, z);
			return;
		}
		double minX = x - LEGACY_SLEEPING_WIDTH / 2.0F;
		double minZ = z - LEGACY_SLEEPING_WIDTH / 2.0F;
		double width = entity.getBbWidth();
		original.call(entity, (minX + (minX + width)) / 2.0, y, (minZ + (minZ + width)) / 2.0);
	}

	@Unique
	private boolean rikka$wokeInBed() {
		return this.getSleepingPos()
			.filter(pos -> this.level().getChunkSource().hasChunk(SectionPos.blockToSectionCoord(pos.getX()), SectionPos.blockToSectionCoord(pos.getZ())))
			.map(pos -> this.level().getBlockState(pos).getBlock() instanceof AbstractBedBlock)
			.orElse(false);
	}
}
