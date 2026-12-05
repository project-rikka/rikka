package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.expression.Definition;
import com.llamalad7.mixinextras.expression.Expression;
import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.mojang.authlib.GameProfile;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.player.ClientInput;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.game.ServerboundPlayerInputPacket;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.player.Input;
import net.minecraft.world.entity.vehicle.boat.AbstractBoat;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec2;
import net.minecraft.world.phys.Vec3;
import org.objectweb.asm.Opcodes;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.Slice;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.movement.LegacyEyeDrop;
import sh.rikka.client.fidelity.movement.LegacyInputPackets;
import sh.rikka.client.fidelity.movement.LegacyStance;
import sh.rikka.client.mods.mechanic.MechanicHooks;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(LocalPlayer.class)
abstract class LocalPlayerMixin extends AbstractClientPlayer implements LegacyEyeDrop {
	@Unique
	private static final double LEGACY_MOVE_THRESHOLD_SQUARED = 9.0E-4;
	@Unique
	private static final float WALKING_IMPULSE = 0.8F;
	@Unique
	private static final int LEGACY_SPRINT_WINDOW = 7;
	@Unique
	private static final double LEGACY_PUSH_OUT_HEIGHT = 0.5;
	@Unique
	private static final double SNEAK_INPUT_FACTOR = 0.3;
	@Unique
	private static final int FAST_INVERSE_SQRT_MAGIC = 0x5f3759df;
	@Unique
	private static final long DOUBLE_FAST_INVERSE_SQRT_MAGIC = 6910469410427058090L;
	@Unique
	private static final float FLIGHT_IMPULSE_FACTOR = 3.0F;
	@Unique
	private static final float SNEAKING_EYE_DROP = 0.2F;
	@Unique
	private static final float EYE_DROP_DECAY = 0.4F;
	@Unique
	private static final double LEGACY_FLIGHT_IMPULSE = 0.15;

	@Shadow
	public ClientInput input;

	@Shadow
	@Final
	protected Minecraft minecraft;

	@Shadow
	protected int sprintTriggerTime;

	@Shadow
	private boolean crouching;

	@Shadow
	private boolean wasSprinting;

	@Unique
	private float rikka$eyeDrop;

	@Unique
	private float rikka$eyeDropOld;

	@Unique
	private boolean rikka$sneakingReported;

	@Unique
	private boolean rikka$sprintStartAllowed;

	protected LocalPlayerMixin(ClientLevel level, GameProfile profile) {
		super(level, profile);
	}

	@Shadow
	public abstract boolean isShiftKeyDown();

	@Shadow
	public abstract boolean isMovingSlowly();

	@Shadow
	public abstract boolean isUnderWater();

	@Shadow
	public abstract boolean isUsingItem();

	@Shadow
	protected abstract boolean shouldStopRunSprinting();

	@Shadow
	protected abstract boolean canStartSprinting();

	@Shadow
	protected abstract boolean vehicleCanSprint(Entity vehicle);

	@Shadow
	protected abstract Vec2 modifyInput(Vec2 input);

	@Shadow
	protected abstract boolean isControlledCamera();

	@Override
	public float rikka$eyeDrop() {
		return this.rikka$eyeDrop;
	}

	@Override
	public float rikka$eyeDrop(float partialTicks) {
		return Mth.lerp(partialTicks, this.rikka$eyeDropOld, this.rikka$eyeDrop);
	}

	@Inject(method = "tick", at = @At("HEAD"))
	private void rikka$rememberEyeDrop(CallbackInfo callback) {
		this.rikka$eyeDropOld = this.rikka$eyeDrop;
	}

	@Inject(method = "<init>", at = @At("RETURN"))
	private void rikka$initialActionState(CallbackInfo callback, @Local(argsOnly = true) Input lastSentInput) {
		boolean freshPlayer = ServerVersion.atMost(ProtocolVersion.v1_15_2);
		this.rikka$sneakingReported = !freshPlayer && lastSentInput.shift();
		if (freshPlayer) {
			this.wasSprinting = false;
		}
	}

	@Inject(method = "move", at = @At("HEAD"))
	private void rikka$settleEyeDrop(CallbackInfo callback) {
		if (!this.noPhysics && ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			this.rikka$eyeDrop *= EYE_DROP_DECAY;
			LegacyStance.publish(this.rikka$eyeDrop);
		}
	}

	@WrapOperation(
		method = "aiStep",
		slice = @Slice(from = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;isControlledCamera()Z")),
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/phys/Vec3;add(DDD)Lnet/minecraft/world/phys/Vec3;", ordinal = 0)
	)
	private Vec3 rikka$legacyFlightImpulse(Vec3 movement, double x, double y, double z, Operation<Vec3> original) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			return original.call(movement, x, y, z);
		}
		double motionY = movement.y;
		if (this.input.keyPresses.shift()) {
			motionY -= LEGACY_FLIGHT_IMPULSE;
		}
		if (this.input.keyPresses.jump()) {
			motionY += LEGACY_FLIGHT_IMPULSE;
		}
		return new Vec3(movement.x, motionY, movement.z);
	}

	@Inject(
		method = "aiStep",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;jumpableVehicle()Lnet/minecraft/world/entity/PlayerRideableJumping;", ordinal = 1)
	)
	private void rikka$legacyOpposedFlightImpulses(CallbackInfo callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_13_2) || !this.getAbilities().flying || !this.isControlledCamera()) {
			return;
		}
		if (!this.input.keyPresses.shift() || !this.input.keyPresses.jump()) {
			return;
		}
		double impulse = ServerVersion.atMost(ProtocolVersion.v1_7_6) ? LEGACY_FLIGHT_IMPULSE : this.getAbilities().getFlyingSpeed() * FLIGHT_IMPULSE_FACTOR;
		Vec3 movement = this.getDeltaMovement();
		this.setDeltaMovement(movement.x, movement.y - impulse + impulse, movement.z);
	}

	@Inject(method = "canAutoJump", at = @At("HEAD"), cancellable = true)
	private void rikka$noLegacyAutoJump(CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_9_3)) {
			callback.setReturnValue(false);
		}
	}

	@WrapOperation(method = {"tick", "sendChanges"}, at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;hasClientLoaded()Z"))
	private boolean rikka$legacyChunkGate(ClientPacketListener listener, Operation<Boolean> original) {
		boolean loaded = original.call(listener);
		if (!ServerVersion.between(ProtocolVersion.v1_14, ProtocolVersion.v1_21_2)) {
			return loaded;
		}
		return loaded && this.level().getChunkSource().hasChunk(SectionPos.blockToSectionCoord(this.getBlockX()), SectionPos.blockToSectionCoord(this.getBlockZ()));
	}

	@Inject(method = "tick", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/AbstractClientPlayer;tick()V", shift = At.Shift.AFTER))
	private void rikka$reportSneakAfterTick(CallbackInfo callback) {
		if (ServerVersion.between(ProtocolVersion.v1_21_2, ProtocolVersion.v1_21_5)) {
			this.rikka$reportSneaking();
		}
	}

	@Inject(method = "sendPosition", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;sendIsSprintingIfNeeded()V", shift = At.Shift.AFTER))
	private void rikka$reportSneakAfterSprint(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21)) {
			this.rikka$reportSneaking();
		}
	}

	@WrapOperation(
		method = "sendChanges",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;send(Lnet/minecraft/network/protocol/Packet;)V", ordinal = 0)
	)
	private void rikka$sendLegacyInput(ClientPacketListener listener, Packet<?> packet, Operation<Void> original) {
		if (packet instanceof ServerboundPlayerInputPacket(Input input) && ServerVersion.atMost(ProtocolVersion.v1_21_5)) {
			LegacyInputPackets.sendInput(input);
		} else {
			original.call(listener, packet);
		}
	}

	@WrapOperation(method = "sendChanges", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;sendIsSprintingIfNeeded()V"))
	private void rikka$noLegacyVehicleSprint(LocalPlayer player, Operation<Void> original) {
		if (ServerVersion.atLeast(ProtocolVersion.v1_19_3)) {
			original.call(player);
		}
	}

	@ModifyExpressionValue(
		method = "sendPosition",
		at = @At(value = "FIELD", target = "Lnet/minecraft/client/player/LocalPlayer;positionReminder:I", opcode = Opcodes.GETFIELD, ordinal = 1)
	)
	private int rikka$legacyPositionReminder(int ticks) {
		return ServerVersion.atMost(ProtocolVersion.v1_8) ? ticks - 1 : ticks;
	}

	@ModifyExpressionValue(
		method = "sendPosition",
		at = @At(value = "FIELD", target = "Lnet/minecraft/client/player/LocalPlayer;lastOnGround:Z", opcode = Opcodes.GETFIELD, ordinal = 0)
	)
	private boolean rikka$legacyIdlePacket(boolean lastOnGround) {
		return ServerVersion.atMost(ProtocolVersion.v1_8) ? !this.onGround() : lastOnGround;
	}

	@WrapOperation(method = "sendPosition", at = @At(value = "INVOKE", target = "Lnet/minecraft/util/Mth;square(D)D"))
	private double rikka$legacyMoveThreshold(double threshold, Operation<Double> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_18) ? LEGACY_MOVE_THRESHOLD_SQUARED : original.call(threshold);
	}

	@Inject(method = "startRiding", at = @At("RETURN"))
	private void rikka$legacyBoatFacing(Entity vehicle, boolean force, boolean sendEventAndTriggers, CallbackInfoReturnable<Boolean> callback) {
		if (callback.getReturnValueZ() && vehicle instanceof AbstractBoat && ServerVersion.atMost(ProtocolVersion.v1_18)) {
			this.yRotO = vehicle.getYRot();
			this.setYRot(vehicle.getYRot());
			this.setYHeadRot(vehicle.getYRot());
		}
	}

	@Inject(method = "aiStep", at = @At("HEAD"))
	private void rikka$rememberSprintStart(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_4)) {
			boolean sneakBlocksSprint = this.input.keyPresses.shift() && ServerVersion.newerThan(ProtocolVersion.v1_7_6);
			this.rikka$sprintStartAllowed = !sneakBlocksSprint && !this.rikka$isWalking();
		}
	}

	@Inject(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/ClientInput;tick()V"))
	private void rikka$legacyCrouching(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			this.crouching = this.isShiftKeyDown() && !this.isSleeping();
		}
	}

	@Inject(
		method = "aiStep",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/tutorial/Tutorial;onInput(Lnet/minecraft/client/player/ClientInput;)V", shift = At.Shift.AFTER)
	)
	private void rikka$legacyInputModification(CallbackInfo callback) {
		if (ServerVersion.current() == ProtocolVersion.v1_21_4 && this.shouldStopRunSprinting()) {
			this.setSprinting(false);
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_21_4)) {
			((ClientInputAccessor) this.input).rikka$setMoveVector(this.modifyInput(this.input.getMoveVector()));
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_7_6) && this.input.keyPresses.shift() && this.rikka$eyeDrop < SNEAKING_EYE_DROP) {
			this.rikka$eyeDrop = SNEAKING_EYE_DROP;
		}
	}

	@Definition(id = "wasShiftKeyDown", local = @Local(type = boolean.class, name = "wasShiftKeyDown"))
	@Expression("wasShiftKeyDown")
	@ModifyExpressionValue(method = "aiStep", at = @At("MIXINEXTRAS:EXPRESSION"))
	private boolean rikka$legacySneakKeepsSprintWindow(boolean wasShiftKeyDown) {
		return wasShiftKeyDown && ServerVersion.newerThan(ProtocolVersion.v1_15_2);
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Input;backward()Z"))
	private boolean rikka$legacyBackwardKeepsSprintWindow(Input input, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_21_4) && original.call(input);
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/ClientInput;hasForwardImpulse()Z"))
	private boolean rikka$legacyWalkingImpulse(ClientInput clientInput, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_4) ? this.rikka$isWalking() : original.call(clientInput);
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;canStartSprinting()Z"))
	private boolean rikka$legacySprintStart(LocalPlayer player, Operation<Boolean> original) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_21_4)) {
			return original.call(player);
		}
		boolean canStart = original.call(player);
		boolean grounded = this.isPassenger() && ServerVersion.newerThan(ProtocolVersion.v1_19_3) ? this.getVehicle().onGround() : this.onGround();
		boolean underwater = ServerVersion.newerThan(ProtocolVersion.v1_12_2) && this.isUnderWater();
		boolean sprintKey = this.input.keyPresses.sprint();
		if ((grounded || underwater) && this.rikka$sprintStartAllowed && canStart) {
			if (this.sprintTriggerTime <= 0 && !sprintKey) {
				this.sprintTriggerTime = MechanicHooks.sprintWindow(LEGACY_SPRINT_WINDOW);
			} else {
				this.setSprinting(true);
			}
		}
		if (this.rikka$canWaterSprint() && canStart && sprintKey) {
			this.setSprinting(true);
		}
		return false;
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;shouldStopRunSprinting()Z"))
	private boolean rikka$legacySprintStop(LocalPlayer player, Operation<Boolean> original) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_21_4)) {
			return original.call(player);
		}
		return this.rikka$shouldCancelSprinting() || this.horizontalCollision && !this.minorHorizontalCollision || !this.rikka$canWaterSprint();
	}

	@Inject(method = "canStartSprinting", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyCanStartSprinting(CallbackInfoReturnable<Boolean> callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_21_7)) {
			return;
		}
		boolean upTo1214 = ServerVersion.atMost(ProtocolVersion.v1_21_4);
		boolean exactly1214 = ServerVersion.current() == ProtocolVersion.v1_21_4;
		boolean modernRiding = ServerVersion.newerThan(ProtocolVersion.v1_19_3);
		callback.setReturnValue(
			!this.isSprinting()
				&& (upTo1214 ? this.rikka$isWalking() : this.input.hasForwardImpulse())
				&& this.rikka$hasEnoughFood()
				&& !this.isUsingItem()
				&& !this.isMobilityRestricted()
				&& (!(modernRiding && this.isPassenger()) || this.vehicleCanSprint(this.getVehicle()))
				&& (!(modernRiding && this.isFallFlying()) || this.isUnderWater() && !upTo1214)
				&& (!(exactly1214 && this.isMovingSlowly()) || this.isUnderWater())
				&& (upTo1214 || !this.isInWater() || this.isUnderWater())
		);
	}

	@Inject(method = "isSprintingPossible", at = @At("HEAD"), cancellable = true)
	private void rikka$legacySprintingPossible(boolean allowedInShallowWater, CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_9)) {
			callback.setReturnValue(
				!this.isMobilityRestricted()
					&& this.rikka$hasEnoughFood()
					&& (!this.isPassenger() || this.vehicleCanSprint(this.getVehicle()))
					&& (allowedInShallowWater || !this.isInShallowWater())
			);
		}
	}

	@Inject(method = "shouldStopSwimSprinting", at = @At("HEAD"), cancellable = true)
	private void rikka$legacySwimSprintStop(CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_4)) {
			callback.setReturnValue(!this.onGround() && !this.input.keyPresses.shift() && this.rikka$shouldCancelSprinting() || !this.isInWater());
		} else if (ServerVersion.atMost(ProtocolVersion.v1_21_7)) {
			callback.setReturnValue(
				this.isMobilityRestricted()
					|| this.isPassenger() && !this.vehicleCanSprint(this.getVehicle())
					|| !this.isInWater()
					|| !this.input.hasForwardImpulse() && !this.onGround() && !this.input.keyPresses.shift()
					|| !this.rikka$hasEnoughFood()
			);
		}
	}

	@Inject(method = "shouldStopRunSprinting", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyRunSprintStop(CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_4)) {
			boolean ridingCamel = this.getVehicle() != null && this.getVehicle().getType() == EntityTypes.CAMEL;
			callback.setReturnValue(
				this.isFallFlying()
					|| this.isMobilityRestricted()
					|| this.isMovingSlowly()
					|| this.isPassenger() && !ridingCamel
					|| this.isUsingItem() && !this.isPassenger() && !this.isUnderWater()
			);
		} else if (ServerVersion.atMost(ProtocolVersion.v1_21_7)) {
			callback.setReturnValue(
				this.isMobilityRestricted()
					|| this.isPassenger() && !this.vehicleCanSprint(this.getVehicle())
					|| !this.input.hasForwardImpulse()
					|| !this.rikka$hasEnoughFood()
					|| this.horizontalCollision && !this.minorHorizontalCollision
					|| this.isInWater() && !this.isUnderWater()
			);
		}
	}

	@WrapOperation(method = "applyInput", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;modifyInput(Lnet/minecraft/world/phys/Vec2;)Lnet/minecraft/world/phys/Vec2;"))
	private Vec2 rikka$alreadyModifiedInput(LocalPlayer player, Vec2 input, Operation<Vec2> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_4) ? input : original.call(player, input);
	}

	@WrapOperation(
		method = "modifyInput",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;modifyInputSpeedForSquareMovement(Lnet/minecraft/world/phys/Vec2;)Lnet/minecraft/world/phys/Vec2;")
	)
	private Vec2 rikka$noLegacySquareInput(Vec2 input, Operation<Vec2> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_4) ? input : original.call(input);
	}

	@WrapOperation(method = "modifyInput", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/phys/Vec2;scale(F)Lnet/minecraft/world/phys/Vec2;", ordinal = 0))
	private Vec2 rikka$noLegacyInputDamping(Vec2 input, float factor, Operation<Vec2> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_21_4) ? input : original.call(input, factor);
	}

	@WrapOperation(method = "modifyInput", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;isMovingSlowly()Z"))
	private boolean rikka$legacySneakSlowdown(LocalPlayer player, Operation<Boolean> original) {
		if (ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return this.input.keyPresses.shift();
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_14_4)) {
			return !this.isSpectator() && (this.input.keyPresses.shift() || original.call(player));
		}
		return original.call(player);
	}

	@Inject(
		method = "aiStep",
		slice = @Slice(from = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;isControlledCamera()Z")),
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Input;shift()Z", ordinal = 0)
	)
	private void rikka$legacyFullSpeedSneakFlight(CallbackInfo callback) {
		if (ServerVersion.between(ProtocolVersion.v1_9, ProtocolVersion.v1_14_4) && this.input.keyPresses.shift()) {
			Vec2 move = this.input.getMoveVector();
			((ClientInputAccessor) this.input).rikka$setMoveVector(new Vec2((float) (move.x / SNEAK_INPUT_FACTOR), (float) (move.y / SNEAK_INPUT_FACTOR)));
		}
	}

	@WrapOperation(
		method = "aiStep",
		slice = @Slice(from = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/ClientInput;hasForwardImpulse()Z")),
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;isSwimming()Z", ordinal = 0)
	)
	private boolean rikka$legacyCrouchWhileSwimming(LocalPlayer player, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_14_1) && original.call(player);
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;isPassenger()Z", ordinal = 0))
	private boolean rikka$legacyCrouchWhileRiding(LocalPlayer player, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_20) && original.call(player);
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;isPassenger()Z", ordinal = 1))
	private boolean rikka$legacyPushOutWhileRiding(LocalPlayer player, Operation<Boolean> original) {
		return ServerVersion.atLeast(ProtocolVersion.v26_3) && original.call(player);
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;onClimbable()Z"))
	private boolean rikka$legacyGlideFromLadder(LocalPlayer player, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_15_1) && original.call(player);
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;jumpFromGround()V"))
	private void rikka$noLegacyJumpIntoFlight(LocalPlayer player, Operation<Void> original) {
		if (ServerVersion.atLeast(ProtocolVersion.v1_20_5)) {
			original.call(player);
		}
	}

	@WrapOperation(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;isInWater()Z"))
	private boolean rikka$noLegacySneakSinking(LocalPlayer player, Operation<Boolean> original) {
		return ServerVersion.newerThan(ProtocolVersion.v1_12_2) && original.call(player);
	}

	@WrapOperation(method = "moveTowardsClosestSpace", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;getY()D"))
	private double rikka$legacyPushOutHeight(LocalPlayer player, Operation<Double> original) {
		double y = original.call(player);
		return ServerVersion.atMost(ProtocolVersion.v1_16_1) ? y + LEGACY_PUSH_OUT_HEIGHT : y;
	}

	@WrapOperation(
		method = "moveTowardsClosestSpace",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;suffocatesAt(Lnet/minecraft/core/BlockPos;)Z", ordinal = 1)
	)
	private boolean rikka$legacyNeighbourSpace(LocalPlayer player, BlockPos pos, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? !this.rikka$legacyFreeAt(pos) : original.call(player, pos);
	}

	@Inject(method = "suffocatesAt", at = @At("HEAD"), cancellable = true)
	private void rikka$legacySuffocation(BlockPos pos, CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			callback.setReturnValue(this.isSwimming() ? !this.freeAt(pos) : !this.rikka$legacyFreeAt(pos));
		}
	}

	@WrapOperation(
		method = "suffocatesAt",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/Level;collidesWithSuffocatingBlock(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/world/phys/AABB;)Z")
	)
	private boolean rikka$legacyColumnSuffocation(Level level, Entity entity, AABB area, Operation<Boolean> original, @Local(argsOnly = true) BlockPos pos) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_16_1)) {
			return original.call(level, entity, area);
		}
		for (int y = Mth.floor(area.minY); y < Mth.ceil(area.maxY); y++) {
			if (!this.freeAt(pos.atY(y))) {
				return true;
			}
		}
		return false;
	}

	@Inject(method = "isHorizontalCollisionMinor", at = @At("HEAD"), cancellable = true)
	private void rikka$noLegacyMinorCollision(Vec3 movement, CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_17_1)) {
			callback.setReturnValue(false);
		}
	}

	@WrapOperation(method = "updateAutoJump", at = @At(value = "INVOKE", target = "Lnet/minecraft/util/Mth;invSqrt(F)F"))
	private float rikka$legacyFastInverseSqrt(float value, Operation<Float> original) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_19_3)) {
			return original.call(value);
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_14_4)) {
			double half = 0.5 * value;
			double guess = Double.longBitsToDouble(DOUBLE_FAST_INVERSE_SQRT_MAGIC - (Double.doubleToRawLongBits(value) >> 1));
			return (float) (guess * (1.5 - half * guess * guess));
		}
		float estimate = Float.intBitsToFloat(FAST_INVERSE_SQRT_MAGIC - (Float.floatToIntBits(value) >> 1));
		return estimate * (1.5F - 0.5F * value * estimate * estimate);
	}

	@Unique
	private void rikka$reportSneaking() {
		boolean sneaking = this.isShiftKeyDown();
		if (sneaking != this.rikka$sneakingReported) {
			LegacyInputPackets.sendShiftKey(this.getId(), sneaking);
			this.rikka$sneakingReported = sneaking;
		}
	}

	@Unique
	private boolean rikka$legacyFreeAt(BlockPos pos) {
		return this.freeAt(pos) && !this.level().getBlockState(pos.above()).isRedstoneConductor(this.level(), pos);
	}

	@Unique
	private boolean rikka$isWalking() {
		if (ServerVersion.newerThan(ProtocolVersion.v1_14_1) && this.isUnderWater()) {
			return this.input.hasForwardImpulse();
		}
		return this.input.getMoveVector().y >= WALKING_IMPULSE;
	}

	@Unique
	private boolean rikka$shouldCancelSprinting() {
		if (ServerVersion.atMost(ProtocolVersion.v1_14_1)) {
			return !(this.input.getMoveVector().y >= WALKING_IMPULSE) || !this.rikka$hasEnoughFood();
		}
		return !this.input.hasForwardImpulse() || !this.rikka$hasEnoughFood();
	}

	@Unique
	private boolean rikka$hasEnoughFood() {
		return ServerVersion.newerThan(ProtocolVersion.v1_19_1) && this.isPassenger() || this.hasEnoughFoodToDoExhaustiveManoeuvres();
	}

	@Unique
	private boolean rikka$canWaterSprint() {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2) || !this.isInWater() || this.isUnderWater();
	}
}
