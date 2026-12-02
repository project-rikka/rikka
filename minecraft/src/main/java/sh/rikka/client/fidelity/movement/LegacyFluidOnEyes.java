package sh.rikka.client.fidelity.movement;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.vehicle.boat.AbstractBoat;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.material.FlowingFluid;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.material.Fluids;
import net.minecraft.world.phys.AABB;
import sh.rikka.client.protocol.ServerVersion;

public final class LegacyFluidOnEyes {
	public static final FluidState NONE = Fluids.EMPTY.defaultFluidState();

	private static final float EYE_FLUID_MARGIN = 0.11111111F;
	private static final float LEVELS_PER_BLOCK = 9.0F;
	private static final int FLOWING_LEVELS = 8;

	private LegacyFluidOnEyes() {
	}

	public static boolean appliesTo() {
		return ServerVersion.atMost(ProtocolVersion.v1_21_11);
	}

	public static boolean onDemand() {
		return ServerVersion.atMost(ProtocolVersion.v1_15_2);
	}

	public static FluidState of(Entity entity) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			return insideMaterial(entity);
		}
		if (ServerVersion.atMost(ProtocolVersion.v1_15_2)) {
			return underLiquid(entity);
		}
		return onEyes(entity, ServerVersion.atMost(ProtocolVersion.v1_20_3) ? EYE_FLUID_MARGIN : 0.0F);
	}

	private static FluidState insideMaterial(Entity entity) {
		if (ServerVersion.newerThan(ProtocolVersion.v1_8) && entity.getVehicle() instanceof AbstractBoat) {
			return NONE;
		}
		double eyeY = LegacyEyeHeight.materialEyeY(entity);
		BlockPos pos = BlockPos.containing(entity.getX(), eyeY, entity.getZ());
		FluidState fluid = entity.level().getFluidState(pos);
		if (fluid.isEmpty()) {
			return NONE;
		}
		float surface = liquidHeightPercent(fluid) - EYE_FLUID_MARGIN;
		float top = pos.getY() + 1 - surface;
		return eyeY < top ? fluid : NONE;
	}

	private static float liquidHeightPercent(FluidState fluid) {
		boolean falling = !fluid.isSource() && fluid.getValue(FlowingFluid.FALLING);
		int meta = fluid.isSource() || falling ? 0 : FLOWING_LEVELS - fluid.getAmount();
		return (meta + 1) / LEVELS_PER_BLOCK;
	}

	private static FluidState underLiquid(Entity entity) {
		if (entity.getVehicle() instanceof AbstractBoat) {
			return NONE;
		}
		Level level = entity.level();
		double eyeY = entity.getEyeY();
		BlockPos pos = BlockPos.containing(entity.getX(), eyeY, entity.getZ());
		FluidState fluid = level.getFluidState(pos);
		float height = ServerVersion.atMost(ProtocolVersion.v1_13_2) ? fluid.getOwnHeight() : fluid.getHeight(level, pos);
		return eyeY < pos.getY() + (height + EYE_FLUID_MARGIN) ? fluid : NONE;
	}

	private static FluidState onEyes(Entity entity, float margin) {
		double eyeY = entity.getEyeY() - margin;
		if (entity.getVehicle() instanceof AbstractBoat boat && !boat.isUnderWater()) {
			AABB box = boat.getBoundingBox();
			if (box.maxY >= eyeY && box.minY <= eyeY) {
				return NONE;
			}
		}
		Level level = entity.level();
		BlockPos pos = BlockPos.containing(entity.getX(), eyeY, entity.getZ());
		FluidState fluid = level.getFluidState(pos);
		return pos.getY() + fluid.getHeight(level, pos) > eyeY ? fluid : NONE;
	}
}
