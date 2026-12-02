package sh.rikka.client.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.PositionAndRotation;
import net.minecraft.world.entity.AbstractInterpolationHandler;
import net.minecraft.world.entity.LinearInterpolationHandler;
import net.minecraft.world.entity.PositionPath;
import net.minecraft.world.entity.vehicle.boat.AbstractBoat;
import net.minecraft.world.phys.Vec3;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyBoatInterpolator extends AbstractInterpolationHandler {
	private static final int DRIFTING_STEPS = 8;
	private static final int RIDDEN_STEPS = 3;
	private static final double RIDDEN_SNAP_DISTANCE_SQUARED = 1.0;

	private final AbstractBoat boat;
	private final PositionAndRotation.Mutable target = new PositionAndRotation.Mutable();

	public LegacyBoatInterpolator(AbstractBoat boat) {
		super(boat, LinearInterpolationHandler.DEFAULT_INTERPOLATION_STEPS);
		this.boat = boat;
	}

	public PositionAndRotation destination() {
		return this.target;
	}

	public void teleportTo(Vec3 position, float yRot, float xRot) {
		this.moveTo(position, yRot, xRot, true);
	}

	@Override
	protected PositionAndRotation.Mutable interpolationData() {
		return this.target;
	}

	@Override
	protected void interpolateTo(PositionPath position, float yRot, float xRot) {
		this.moveTo(position.endPosition(), yRot, xRot, false);
	}

	@Override
	protected void startInterpolating(PositionPath position, float yRot, float xRot) {
	}

	@Override
	protected void doInterpolate() {
	}

	@Override
	public void interpolate() {
	}

	@Override
	public boolean hasActiveInterpolation() {
		return false;
	}

	@Override
	public void cancel() {
	}

	private void moveTo(Vec3 position, float yRot, float xRot, boolean teleport) {
		LegacyBoat legacy = (LegacyBoat) this.boat;
		if (teleport && this.boat.isVehicle() && ServerVersion.newerThan(ProtocolVersion.v1_7_6)) {
			this.boat.xo = position.x;
			this.boat.yo = position.y;
			this.boat.zo = position.z;
			legacy.rikka$setInterpolationSteps(0);
			this.boat.setPos(position);
			this.boat.setYRot(yRot % 360.0F);
			this.boat.setXRot(xRot % 360.0F);
			this.boat.setDeltaMovement(Vec3.ZERO);
			legacy.rikka$setServerVelocity(Vec3.ZERO);
			return;
		}
		if (legacy.rikka$isDriftingEmpty()) {
			legacy.rikka$setInterpolationSteps(DRIFTING_STEPS);
		} else {
			if (this.boat.distanceToSqr(position) <= RIDDEN_SNAP_DISTANCE_SQUARED) {
				return;
			}
			legacy.rikka$setInterpolationSteps(RIDDEN_STEPS);
		}
		this.target.set(position, yRot, xRot);
		this.boat.setDeltaMovement(legacy.rikka$serverVelocity());
	}
}
