package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.core.PositionAndRotation;
import net.minecraft.core.particles.ParticleTypes;
import net.minecraft.tags.FluidTags;
import net.minecraft.util.Mth;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.InterpolationHandler;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.MoverType;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.entity.vehicle.VehicleEntity;
import net.minecraft.world.entity.vehicle.boat.AbstractBoat;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.movement.LegacyBoat;
import sh.rikka.client.fidelity.movement.LegacyBoatInterpolator;
import sh.rikka.client.fidelity.movement.LegacyRidingOffsets;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(AbstractBoat.class)
abstract class AbstractBoatMixin extends VehicleEntity implements LegacyBoat {
	@Unique
	private static final double MIN_SPEED_FACTOR = 0.07;
	@Unique
	private static final double MAX_SPEED = 0.35;
	@Unique
	private static final double SPEED_FACTOR_STEPS = 35.0;
	@Unique
	private static final int SUBMERSION_SLICES = 5;
	@Unique
	private static final double SLICE_DROP = 0.125;
	@Unique
	private static final double OLD_SPLASH_SPEED = 0.2625;
	@Unique
	private static final double SPLASH_SPEED = 0.2975;
	@Unique
	private static final double BUOYANCY = 0.04;
	@Unique
	private static final double SUBMERGED_LIFT = 0.007;
	@Unique
	private static final double PADDLE_FORCE = 0.05;
	@Unique
	private static final double GROUND_DRAG = 0.5;
	@Unique
	private static final double HORIZONTAL_DRAG = 0.99;
	@Unique
	private static final double VERTICAL_DRAG = 0.95;
	@Unique
	private static final double TURN_THRESHOLD_SQUARED = 0.001;
	@Unique
	private static final double MAX_TURN = 20.0;
	@Unique
	private static final double CORNER_OFFSET = 0.8;

	@Unique
	private static final float MAX_OUT_OF_CONTROL_TICKS = 60.0F;

	@Shadow
	private AbstractBoat.Status status;

	@Shadow
	private float outOfControlTicks;

	@Unique
	private double rikka$speedFactor = MIN_SPEED_FACTOR;

	@Unique
	private int rikka$interpolationSteps;

	@Unique
	private Vec3 rikka$serverVelocity = Vec3.ZERO;

	@Unique
	private @Nullable LegacyBoatInterpolator rikka$interpolator;

	@Unique
	private boolean rikka$driftingEmpty = true;

	protected AbstractBoatMixin(EntityType<?> type, Level level) {
		super(type, level);
	}

	@Override
	public void rikka$setInterpolationSteps(int steps) {
		this.rikka$interpolationSteps = steps;
	}

	@Override
	public boolean rikka$isDriftingEmpty() {
		return this.rikka$driftingEmpty;
	}

	@Override
	public void rikka$teleportTo(Vec3 position, float yRot, float xRot) {
		if (this.rikka$interpolator != null) {
			this.rikka$interpolator.teleportTo(position, yRot, xRot);
		}
	}

	@Override
	public Vec3 rikka$serverVelocity() {
		return this.rikka$serverVelocity;
	}

	@Override
	public void rikka$setServerVelocity(Vec3 velocity) {
		this.rikka$serverVelocity = velocity;
	}

	@Override
	protected void addPassenger(Entity passenger) {
		super.addPassenger(passenger);
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			this.rikka$driftingEmpty = !(passenger instanceof Player player && player.isLocalPlayer());
		}
	}

	@Override
	public void lerpMotion(Vec3 movement) {
		super.lerpMotion(movement);
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			this.rikka$serverVelocity = movement;
		}
	}

	@Inject(method = "push", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyPush(Entity entity, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			callback.cancel();
			super.push(entity);
		}
	}

	@Inject(method = "createInterpolationHandler", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyInterpolation(CallbackInfoReturnable<InterpolationHandler> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			this.rikka$interpolator = new LegacyBoatInterpolator((AbstractBoat) (Object) this);
			callback.setReturnValue(this.rikka$interpolator);
		}
	}

	@Inject(method = "onPassengerTurned", at = @At("HEAD"), cancellable = true)
	private void rikka$noLegacyPassengerClamp(Entity passenger, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			callback.cancel();
			super.onPassengerTurned(passenger);
		}
	}

	@Inject(method = "checkFallDamage", at = @At("HEAD"))
	private void rikka$legacyFall(double ya, boolean onGround, BlockState onState, BlockPos pos, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			this.status = AbstractBoat.Status.ON_LAND;
		}
	}

	@Inject(method = "canAddPassenger", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyPassengers(Entity passenger, CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			callback.setReturnValue(super.canAddPassenger(passenger));
		}
	}

	@Inject(method = "positionRider", at = @At("HEAD"), cancellable = true)
	private void rikka$legacySeat(Entity passenger, Entity.MoveFunction moveFunction, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			Vec3 seat = LegacyRidingOffsets.mountedOffset(this, passenger).add(this.position());
			moveFunction.accept(passenger, seat.x, seat.y + LegacyRidingOffsets.heightOffset(passenger), seat.z);
			callback.cancel();
		}
	}

	@Inject(method = "interact", at = @At("HEAD"), cancellable = true)
	private void rikka$noLegacyBoatLeash(Player player, InteractionHand hand, Vec3 location, CallbackInfoReturnable<InteractionResult> callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_20_5)) {
			return;
		}
		boolean boards = !player.isSecondaryUseActive() && this.outOfControlTicks < MAX_OUT_OF_CONTROL_TICKS && (this.level().isClientSide() || player.startRiding(this));
		callback.setReturnValue(boards ? InteractionResult.SUCCESS : InteractionResult.PASS);
	}

	@WrapOperation(
		method = "floatBoat",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/Level;noCollision(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/world/phys/AABB;)Z")
	)
	private boolean rikka$legacyAlwaysSurface(Level level, Entity entity, AABB box, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_20_5) || original.call(level, entity, box);
	}

	@Inject(method = "tick", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyTick(CallbackInfo callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_8)) {
			return;
		}
		callback.cancel();
		super.tick();
		if (this.getHurtTime() > 0) {
			this.setHurtTime(this.getHurtTime() - 1);
		}
		if (this.getDamage() > 0.0F) {
			this.setDamage(this.getDamage() - 1.0F);
		}
		this.xo = this.getX();
		this.yo = this.getY();
		this.zo = this.getZ();
		double submerged = this.rikka$submergedFraction();
		double oldSpeed = this.getDeltaMovement().horizontalDistance();
		this.rikka$splash(oldSpeed);
		if (this.level().isClientSide() && this.rikka$driftingEmpty) {
			this.rikka$drift();
			return;
		}
		if (submerged < 1.0) {
			this.setDeltaMovement(this.getDeltaMovement().add(0.0, BUOYANCY * (submerged * 2.0 - 1.0), 0.0));
		} else {
			if (this.getDeltaMovement().y < 0.0) {
				this.setDeltaMovement(this.getDeltaMovement().multiply(1.0, 0.5, 1.0));
			}
			this.setDeltaMovement(this.getDeltaMovement().add(0.0, SUBMERGED_LIFT, 0.0));
		}
		LivingEntity driver = this.getControllingPassenger();
		if (driver != null) {
			float heading = driver.getYRot() - driver.xxa * 90.0F;
			double xAcceleration = -Math.sin(heading * Math.PI / 180.0) * this.rikka$speedFactor * driver.zza * PADDLE_FORCE;
			double zAcceleration = Math.cos(heading * Math.PI / 180.0) * this.rikka$speedFactor * driver.zza * PADDLE_FORCE;
			this.setDeltaMovement(this.getDeltaMovement().add(xAcceleration, 0.0, zAcceleration));
		}
		double newSpeed = this.getDeltaMovement().horizontalDistance();
		if (newSpeed > MAX_SPEED) {
			double limit = MAX_SPEED / newSpeed;
			this.setDeltaMovement(this.getDeltaMovement().multiply(limit, 1.0, limit));
			newSpeed = MAX_SPEED;
		}
		if (newSpeed > oldSpeed && this.rikka$speedFactor < MAX_SPEED) {
			this.rikka$speedFactor = Math.min(MAX_SPEED, this.rikka$speedFactor + (MAX_SPEED - this.rikka$speedFactor) / SPEED_FACTOR_STEPS);
		} else {
			this.rikka$speedFactor = Math.max(MIN_SPEED_FACTOR, this.rikka$speedFactor - (this.rikka$speedFactor - MIN_SPEED_FACTOR) / SPEED_FACTOR_STEPS);
		}
		this.rikka$breakFragileBlocks();
		if (this.onGround()) {
			this.setDeltaMovement(this.getDeltaMovement().scale(GROUND_DRAG));
		}
		this.move(MoverType.SELF, this.getDeltaMovement());
		if (!this.horizontalCollision || oldSpeed <= SPLASH_SPEED) {
			this.setDeltaMovement(this.getDeltaMovement().multiply(HORIZONTAL_DRAG, VERTICAL_DRAG, HORIZONTAL_DRAG));
		}
		this.setXRot(0.0F);
		double deltaX = this.xo - this.getX();
		double deltaZ = this.zo - this.getZ();
		if (deltaX * deltaX + deltaZ * deltaZ > TURN_THRESHOLD_SQUARED) {
			double turn = Mth.clamp(Mth.wrapDegrees(Mth.atan2(deltaZ, deltaX) * 180.0 / Math.PI - this.getYRot()), -MAX_TURN, MAX_TURN);
			this.setYRot((float) (this.getYRot() + turn));
		}
	}

	@Unique
	private double rikka$submergedFraction() {
		AABB box = this.getBoundingBox();
		double fraction = 0.0;
		for (int slice = 0; slice < SUBMERSION_SLICES; slice++) {
			double minY = box.minY + box.getYsize() * slice / SUBMERSION_SLICES - SLICE_DROP;
			double maxY = box.minY + box.getYsize() * (slice + 1) / SUBMERSION_SLICES - SLICE_DROP;
			AABB part = new AABB(box.minX, minY, box.minZ, box.maxX, maxY, box.maxZ);
			if (BlockPos.betweenClosedStream(part).anyMatch(pos -> this.level().getFluidState(pos).is(FluidTags.WATER))) {
				fraction += 1.0 / SUBMERSION_SLICES;
			}
		}
		return fraction;
	}

	@Unique
	private void rikka$splash(double speed) {
		if (speed <= (ServerVersion.atMost(ProtocolVersion.v1_7_6) ? OLD_SPLASH_SPEED : SPLASH_SPEED)) {
			return;
		}
		double cos = Math.cos(this.getYRot() * Math.PI / 180.0);
		double sin = Math.sin(this.getYRot() * Math.PI / 180.0);
		Vec3 motion = this.getDeltaMovement();
		for (int i = 0; i < 1 + speed * 60.0; i++) {
			double forward = this.random.nextFloat() * 2.0F - 1.0F;
			double sideways = (this.random.nextInt(2) * 2 - 1) * 0.7;
			double x;
			double z;
			if (this.random.nextBoolean()) {
				x = this.getX() - cos * forward * 0.8 + sin * sideways;
				z = this.getZ() - sin * forward * 0.8 - cos * sideways;
			} else {
				x = this.getX() + cos + sin * forward * 0.7;
				z = this.getZ() + sin - cos * forward * 0.7;
			}
			this.level().addParticle(ParticleTypes.SPLASH, x, this.getY() - SLICE_DROP, z, motion.x, motion.y, motion.z);
		}
	}

	@Unique
	private void rikka$drift() {
		if (this.rikka$interpolationSteps > 0 && this.rikka$interpolator != null) {
			PositionAndRotation target = this.rikka$interpolator.destination();
			int steps = this.rikka$interpolationSteps;
			double x = this.getX() + (target.position().x - this.getX()) / steps;
			double y = this.getY() + (target.position().y - this.getY()) / steps;
			double z = this.getZ() + (target.position().z - this.getZ()) / steps;
			double yRot = this.getYRot() + Mth.wrapDegrees(target.yRot() - this.getYRot()) / steps;
			double xRot = this.getXRot() + (target.xRot() - this.getXRot()) / steps;
			this.rikka$interpolationSteps--;
			this.setPos(x, y, z);
			this.setRot((float) yRot, (float) xRot);
			return;
		}
		Vec3 motion = this.getDeltaMovement();
		this.setPos(this.getX() + motion.x, this.getY() + motion.y, this.getZ() + motion.z);
		if (this.onGround()) {
			this.setDeltaMovement(this.getDeltaMovement().scale(GROUND_DRAG));
		}
		this.setDeltaMovement(this.getDeltaMovement().multiply(HORIZONTAL_DRAG, VERTICAL_DRAG, HORIZONTAL_DRAG));
	}

	@Unique
	private void rikka$breakFragileBlocks() {
		for (int corner = 0; corner < 4; corner++) {
			int x = Mth.floor(this.getX() + (corner % 2 - 0.5) * CORNER_OFFSET);
			int z = Mth.floor(this.getZ() + (corner / 2 - 0.5) * CORNER_OFFSET);
			for (int layer = 0; layer < 2; layer++) {
				BlockPos pos = new BlockPos(x, Mth.floor(this.getY()) + layer, z);
				Block block = this.level().getBlockState(pos).getBlock();
				if (block == Blocks.SNOW) {
					this.level().setBlockAndUpdate(pos, Blocks.AIR.defaultBlockState());
					this.horizontalCollision = false;
				} else if (block == Blocks.LILY_PAD) {
					this.level().destroyBlock(pos, true);
					this.horizontalCollision = false;
				}
			}
		}
	}
}
