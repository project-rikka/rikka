package sh.rikka.client.mixin.fidelity.movement;

import com.google.common.collect.ImmutableList;
import java.util.List;
import com.llamalad7.mixinextras.expression.Definition;
import com.llamalad7.mixinextras.expression.Expression;
import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.tags.TagKey;
import net.minecraft.util.Mth;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityFluidInteraction;
import net.minecraft.world.entity.InsideBlockEffectApplier;
import net.minecraft.world.entity.Leashable;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.SlimeBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.Slice;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import org.objectweb.asm.Opcodes;
import sh.rikka.client.fidelity.movement.LegacyEyeHeight;
import sh.rikka.client.fidelity.movement.LegacyFluidOnEyes;
import sh.rikka.client.fidelity.movement.LegacyInsideBlocks;
import sh.rikka.client.fidelity.movement.LegacyFluidCurrents;
import sh.rikka.client.fidelity.movement.LegacyLanding;
import sh.rikka.client.fidelity.movement.LegacyTurn;
import sh.rikka.client.fidelity.movement.LegacyRidingOffsets;
import sh.rikka.client.fidelity.movement.LegacyStepCollision;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Entity.class)
abstract class EntityMixin implements LegacyFluidCurrents {
	@Unique
	private static final float MIN_INPUT_LENGTH_SQUARED = 1.0E-4F;
	@Unique
	private static final double LEGACY_INSIDE_BLOCK_MARGIN = 1.0E-3;
	@Unique
	private static final double OLD_INSIDE_BLOCK_MARGIN = 1.0E-7;

	@Shadow
	@Final
	private EntityFluidInteraction fluidInteraction;

	@Shadow
	private float eyeHeight;

	@Shadow
	@Final
	protected InsideBlockEffectApplier.StepBasedCollector insideEffectCollector;

	@Shadow
	public double fallDistance;

	@Shadow
	public boolean verticalCollision;

	@Shadow
	public abstract Vec3 getDeltaMovement();

	@Shadow
	public abstract boolean isAlive();

	@Shadow
	protected abstract boolean isAffectedByBlocks();

	@Unique
	private FluidState rikka$fluidOnEyes = LegacyFluidOnEyes.NONE;

	@Override
	public void rikka$withWaterCurrentOnly(Runnable update) {
		((LegacyFluidCurrents) this.fluidInteraction).rikka$withWaterCurrentOnly(update);
	}

	@Inject(method = "calculateViewVector(FF)Lnet/minecraft/world/phys/Vec3;", at = @At("HEAD"), cancellable = true)
	private static void rikka$legacyViewVector(float xRot, float yRot, CallbackInfoReturnable<Vec3> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			callback.setReturnValue(Vec3.directionFromRotation(xRot, yRot));
		}
	}

	@Inject(method = "getInputVector", at = @At("HEAD"), cancellable = true)
	private static void rikka$legacyInputVector(Vec3 input, float speed, float yRot, CallbackInfoReturnable<Vec3> callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return;
		}
		float strafe = (float) input.x;
		float forward = (float) input.z;
		float length = strafe * strafe + forward * forward;
		if (length < MIN_INPUT_LENGTH_SQUARED) {
			callback.setReturnValue(Vec3.ZERO);
			return;
		}
		float scale = speed / Math.max(Mth.sqrt(length), 1.0F);
		strafe *= scale;
		forward *= scale;
		float angle = ServerVersion.atMost(ProtocolVersion.v1_8) ? yRot * (float) Math.PI / 180.0F : yRot * (float) (Math.PI / 180.0);
		float sin = Mth.sin(angle);
		float cos = Mth.cos(angle);
		callback.setReturnValue(new Vec3(strafe * cos - forward * sin, input.y, forward * cos + strafe * sin));
	}

	@Inject(method = "setSwimming", at = @At("HEAD"), cancellable = true)
	private void rikka$noLegacySwimming(boolean swimming, CallbackInfo callback) {
		if (swimming && ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			callback.cancel();
		}
	}

	@ModifyExpressionValue(method = "isInLava", at = @At(value = "FIELD", target = "Lnet/minecraft/world/entity/Entity;firstTick:Z", opcode = Opcodes.GETFIELD))
	private boolean rikka$lavaOnFirstTick(boolean firstTick) {
		return firstTick && ServerVersion.newerThan(ProtocolVersion.v1_13_2);
	}

	@WrapOperation(
		method = "collideWithShapes",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/core/Direction;axisStepOrder(Lnet/minecraft/world/phys/Vec3;)Lcom/google/common/collect/ImmutableList;")
	)
	private static ImmutableList<Direction.Axis> rikka$legacyCollisionOrder(Vec3 movement, Operation<ImmutableList<Direction.Axis>> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? LegacyStepCollision.VERTICAL_FIRST_AXIS_ORDER : original.call(movement);
	}

	@WrapOperation(
		method = "checkInsideBlocks(Ljava/util/List;Lnet/minecraft/world/entity/InsideBlockEffectApplier$StepBasedCollector;)V",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/core/Direction;axisStepOrder(Lnet/minecraft/world/phys/Vec3;)Lcom/google/common/collect/ImmutableList;")
	)
	private ImmutableList<Direction.Axis> rikka$legacyInsideBlockOrder(Vec3 movement, Operation<ImmutableList<Direction.Axis>> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? LegacyStepCollision.VERTICAL_FIRST_AXIS_ORDER : original.call(movement);
	}

	@WrapOperation(method = "move", at = @At(value = "INVOKE", target = "Lnet/minecraft/util/Mth;equal(DD)Z"))
	private boolean rikka$exactHorizontalCollision(double wanted, double moved, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? wanted == moved : original.call(wanted, moved);
	}

	@WrapOperation(method = {"setYRot", "setXRot"}, at = @At(value = "INVOKE", target = "Ljava/lang/Float;isFinite(F)Z"))
	private boolean rikka$acceptAnyLocalRotation(float rotation, Operation<Boolean> original) {
		return original.call(rotation) || (Object) this instanceof LocalPlayer && ServerVersion.atMost(ProtocolVersion.v1_16_4);
	}

	@Inject(method = "collide(Lnet/minecraft/world/phys/Vec3;)Lnet/minecraft/world/phys/Vec3;", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyStepCollision(Vec3 movement, CallbackInfoReturnable<Vec3> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_20_5)) {
			callback.setReturnValue(LegacyStepCollision.collide((Entity) (Object) this, movement));
		}
	}

	@WrapOperation(
		method = "collide(Lnet/minecraft/world/phys/Vec3;)Lnet/minecraft/world/phys/Vec3;",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/phys/AABB;expandTowards(DDD)Lnet/minecraft/world/phys/AABB;", ordinal = 0)
	)
	private AABB rikka$entityCollisionsWithoutStep(AABB box, double x, double y, double z, Operation<AABB> original) {
		return ServerVersion.atMost(ProtocolVersion.v26_2) ? box : original.call(box, x, y, z);
	}

	@WrapOperation(
		method = "move",
		slice = @Slice(from = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;collide(Lnet/minecraft/world/phys/Vec3;)Lnet/minecraft/world/phys/Vec3;")),
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/phys/Vec3;lengthSqr()D", ordinal = 1)
	)
	private double rikka$dropTinyMovement(Vec3 delta, Operation<Double> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21) ? Double.MAX_VALUE : original.call(delta);
	}

	@WrapOperation(method = "setXRot", at = @At(value = "INVOKE", target = "Ljava/lang/Math;clamp(FFF)F"))
	private float rikka$unclampedPitch(float value, float min, float max, Operation<Float> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21) ? value : original.call(value, min, max);
	}

	@ModifyExpressionValue(
		method = "checkInsideBlocks(Lnet/minecraft/world/phys/Vec3;Lnet/minecraft/world/phys/Vec3;Lnet/minecraft/world/entity/InsideBlockEffectApplier$StepBasedCollector;Lit/unimi/dsi/fastutil/longs/LongSet;I)I",
		at = @At(value = "CONSTANT", args = "doubleValue=9.999999747378752E-6")
	)
	private double rikka$legacyInsideBlockMargin(double margin) {
		if (ServerVersion.atMost(ProtocolVersion.v1_19_1)) {
			return LEGACY_INSIDE_BLOCK_MARGIN;
		}
		return ServerVersion.atMost(ProtocolVersion.v1_21) ? OLD_INSIDE_BLOCK_MARGIN : margin;
	}

	@ModifyExpressionValue(method = "checkFallDamage", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;isInWater()Z"))
	private boolean rikka$deferLegacyFallAccumulation(boolean inWater) {
		return inWater || ServerVersion.atMost(ProtocolVersion.v1_21_4);
	}

	@Inject(method = "checkFallDamage", at = @At("TAIL"))
	private void rikka$legacyFallAccumulation(double ya, boolean onGround, BlockState onState, BlockPos pos, CallbackInfo callback) {
		if (!onGround && ya < 0.0 && ServerVersion.atMost(ProtocolVersion.v1_21_4)) {
			this.fallDistance = (float) this.fallDistance - (float) ya;
		}
	}

	@Inject(method = "addMovementThisTick", at = @At("HEAD"), cancellable = true)
	private void rikka$noMovementSteps(CallbackInfo callback) {
		if (ServerVersion.olderThan(ProtocolVersion.v1_21_5)) {
			callback.cancel();
		}
	}

	@Inject(method = "interact", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyLeashInteraction(Player player, InteractionHand hand, Vec3 location, CallbackInfoReturnable<InteractionResult> callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_21_5)) {
			return;
		}
		ItemStack held = player.getItemInHand(hand);
		if (this.isAlive() && this instanceof Leashable leashable) {
			if (leashable.getLeashHolder() != player) {
				if (held.is(Items.LEAD) && leashable.canHaveALeashAttachedTo(player)) {
					held.shrink(1);
					callback.setReturnValue(InteractionResult.SUCCESS);
					return;
				}
			} else {
				callback.setReturnValue(InteractionResult.SUCCESS.withoutItem());
				return;
			}
		}
		callback.setReturnValue(InteractionResult.PASS);
	}

	@ModifyExpressionValue(method = "move", at = @At(value = "FIELD", target = "Lnet/minecraft/world/entity/Entity;horizontalCollision:Z", ordinal = 2, opcode = Opcodes.GETFIELD))
	private boolean rikka$restituteOnAnyVerticalCollision(boolean horizontalCollision) {
		return horizontalCollision || this.verticalCollision && ServerVersion.atMost(ProtocolVersion.v26_1);
	}

	@ModifyExpressionValue(
		method = "restituteMovementAfterCollisions",
		at = @At(value = "FIELD", target = "Lnet/minecraft/world/entity/Entity;verticalCollisionBelow:Z", opcode = Opcodes.GETFIELD)
	)
	private boolean rikka$treatEveryVerticalCollisionAsLanding(boolean below) {
		return below || ServerVersion.atMost(ProtocolVersion.v26_1);
	}

	@Definition(id = "y", field = "Lnet/minecraft/world/phys/Vec3;y:D")
	@Definition(id = "currentMovement", local = @Local(type = Vec3.class, name = "currentMovement"))
	@Expression("-currentMovement.y <= ?")
	@ModifyExpressionValue(method = "restituteMovementAfterCollisions", at = @At("MIXINEXTRAS:EXPRESSION"))
	private boolean rikka$bounceWhenFalling(boolean original, @Local(name = "currentMovement") Vec3 currentMovement) {
		return ServerVersion.atMost(ProtocolVersion.v26_1) ? !(currentMovement.y < 0.0) : original;
	}

	@WrapOperation(
		method = "restituteMovementAfterCollisions",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/phys/Vec3;with(Lnet/minecraft/core/Direction$Axis;D)Lnet/minecraft/world/phys/Vec3;", ordinal = 2)
	)
	private Vec3 rikka$legacyVerticalRestitution(
		Vec3 movement,
		Direction.Axis axis,
		double value,
		Operation<Vec3> original,
		@Local(name = "restitution") double restitution,
		@Local(argsOnly = true) BlockState effectState
	) {
		if (LegacyLanding.appliesTo()) {
			return original.call(movement, axis, LegacyLanding.verticalMotion((Entity) (Object) this, effectState, this.getDeltaMovement().y));
		}
		double restituted = ServerVersion.atMost(ProtocolVersion.v26_1) ? -this.getDeltaMovement().y * restitution : value;
		return original.call(movement, axis, restituted);
	}

	@Inject(method = "move", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;getBlockSpeedFactor()F"))
	private void rikka$legacyBlockEffectsInsideMove(CallbackInfo callback, @Local(name = "effectState") BlockState effectState) {
		Entity self = (Entity) (Object) this;
		if (LegacyLanding.walksAfterLanding() && self.onGround() && self.isLocalInstanceAuthoritative() && !self.isPassenger()) {
			LegacyLanding.walkOn(self, effectState);
		}
		if (LegacyInsideBlocks.appliesTo(self) && this.isAffectedByBlocks()) {
			LegacyInsideBlocks.check(self, this.insideEffectCollector);
		}
	}

	@WrapOperation(
		method = "applyEffectsFromBlocks(Ljava/util/List;)V",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/world/level/block/Block;stepOn(Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/entity/Entity;)V"
		)
	)
	private void rikka$noLateSlimeWalk(Block block, Level level, BlockPos pos, BlockState state, Entity entity, Operation<Void> original) {
		if (!(block instanceof SlimeBlock) || !LegacyLanding.walksAfterLanding()) {
			original.call(block, level, pos, state, entity);
		}
	}

	@ModifyReturnValue(method = "getEyeHeight()F", at = @At("RETURN"))
	private float rikka$legacyEyeHeight(float eyeHeight) {
		Entity self = (Entity) (Object) this;
		return LegacyEyeHeight.appliesTo(self) ? LegacyEyeHeight.of(self, eyeHeight) : eyeHeight;
	}

	@Inject(method = "baseTick", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;updateFluidInteraction()Z", shift = At.Shift.AFTER))
	private void rikka$updateLegacyFluidOnEyes(CallbackInfo callback) {
		if (LegacyFluidOnEyes.appliesTo()) {
			this.rikka$fluidOnEyes = LegacyFluidOnEyes.of((Entity) (Object) this);
		}
	}

	@ModifyReturnValue(method = "isEyeInFluid", at = @At("RETURN"))
	private boolean rikka$legacyEyeInFluid(boolean inside, @Local(argsOnly = true) TagKey<Fluid> fluid) {
		if (!LegacyFluidOnEyes.appliesTo()) {
			return inside;
		}
		FluidState onEyes = LegacyFluidOnEyes.onDemand() ? LegacyFluidOnEyes.of((Entity) (Object) this) : this.rikka$fluidOnEyes;
		return onEyes.is(fluid);
	}

	@ModifyReturnValue(method = "getEyeY", at = @At("RETURN"))
	private double rikka$legacyEyeY(double eyeY) {
		Entity self = (Entity) (Object) this;
		return LegacyEyeHeight.appliesTo(self) ? LegacyEyeHeight.eyeY(self, self.getY(), this.eyeHeight) : eyeY;
	}

	@ModifyReturnValue(method = "getEyePosition(F)Lnet/minecraft/world/phys/Vec3;", at = @At("RETURN"))
	private Vec3 rikka$legacyEyePosition(Vec3 eye, @Local(argsOnly = true) float partialTicks) {
		Entity self = (Entity) (Object) this;
		if (!LegacyEyeHeight.appliesTo(self)) {
			return eye;
		}
		return new Vec3(eye.x, LegacyEyeHeight.eyeY(self, Mth.lerp(partialTicks, self.yo, self.getY()), this.eyeHeight, partialTicks), eye.z);
	}

	@WrapOperation(
		method = "restituteMovementAfterCollisions",
		at = {
			@At(value = "INVOKE", target = "Lnet/minecraft/world/phys/Vec3;with(Lnet/minecraft/core/Direction$Axis;D)Lnet/minecraft/world/phys/Vec3;", ordinal = 0),
			@At(value = "INVOKE", target = "Lnet/minecraft/world/phys/Vec3;with(Lnet/minecraft/core/Direction$Axis;D)Lnet/minecraft/world/phys/Vec3;", ordinal = 1)
		}
	)
	private Vec3 rikka$legacyHorizontalStop(Vec3 movement, Direction.Axis axis, double value, Operation<Vec3> original) {
		return original.call(movement, axis, ServerVersion.atMost(ProtocolVersion.v26_1) ? 0.0 : value);
	}

	@Definition(id = "movementLength", local = @Local(type = double.class, name = "movementLength"))
	@Expression("movementLength > ?")
	@ModifyExpressionValue(method = "move", at = @At("MIXINEXTRAS:EXPRESSION"))
	private boolean rikka$legacyEveryMovementApplies(boolean moved) {
		return moved || ServerVersion.atMost(ProtocolVersion.v1_13_2);
	}

	@Definition(id = "movementLength", local = @Local(type = double.class, name = "movementLength"))
	@Expression("movementLength >= 1.0")
	@ModifyExpressionValue(method = "move", at = @At("MIXINEXTRAS:EXPRESSION"))
	private boolean rikka$noLegacyFallResetClip(boolean far) {
		return far && ServerVersion.newerThan(ProtocolVersion.v1_17_1);
	}

	@WrapOperation(
		method = "applyEffectsFromBlocks(Ljava/util/List;)V",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/world/entity/Entity;checkInsideBlocks(Ljava/util/List;Lnet/minecraft/world/entity/InsideBlockEffectApplier$StepBasedCollector;)V"
		)
	)
	private void rikka$noSweptLegacyInsideBlocks(
		Entity entity,
		List<?> movements,
		InsideBlockEffectApplier.StepBasedCollector collector,
		Operation<Void> original
	) {
		if (!LegacyInsideBlocks.appliesTo(entity)) {
			original.call(entity, movements, collector);
		}
	}

	@Inject(method = "turn", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyMouseTurn(double xo, double yo, CallbackInfo callback) {
		if ((Object) this instanceof LocalPlayer && LegacyTurn.appliesTo()) {
			LegacyTurn.turn((Entity) (Object) this, xo, yo);
			callback.cancel();
		}
	}

	@WrapOperation(
		method = "positionRider(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/world/entity/Entity$MoveFunction;)V",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;getVehicleAttachmentPoint(Lnet/minecraft/world/entity/Entity;)Lnet/minecraft/world/phys/Vec3;")
	)
	private Vec3 rikka$legacyRiderOffset(Entity passenger, Entity vehicle, Operation<Vec3> original) {
		if (ServerVersion.atMost(ProtocolVersion.v1_20)) {
			return new Vec3(0.0, -LegacyRidingOffsets.heightOffset(passenger), 0.0);
		}
		return original.call(passenger, vehicle);
	}

	@WrapOperation(
		method = "getPassengerRidingPosition",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/world/entity/Entity;getPassengerAttachmentPoint(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/world/entity/EntityDimensions;F)Lnet/minecraft/world/phys/Vec3;"
		)
	)
	private Vec3 rikka$legacyPassengerSeat(Entity vehicle, Entity passenger, EntityDimensions dimensions, float scale, Operation<Vec3> original) {
		if (ServerVersion.atMost(ProtocolVersion.v1_20)) {
			return LegacyRidingOffsets.mountedOffset(vehicle, passenger).yRot(-vehicle.getYRot() * (float) (Math.PI / 180.0));
		}
		return original.call(vehicle, passenger, dimensions, scale);
	}

	@WrapOperation(
		method = "getFluidInteractionBox",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;modifyPassengerFluidInteractionBox(Lnet/minecraft/world/phys/AABB;)Lnet/minecraft/world/phys/AABB;")
	)
	private AABB rikka$keepPassengerFluidBox(Entity vehicle, AABB passengerBox, Operation<AABB> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_11) ? passengerBox : original.call(vehicle, passengerBox);
	}
}
