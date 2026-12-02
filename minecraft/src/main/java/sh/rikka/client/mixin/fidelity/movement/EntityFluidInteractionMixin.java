package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.expression.Definition;
import com.llamalad7.mixinextras.expression.Expression;
import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.core.BlockPos;
import net.minecraft.tags.FluidTags;
import net.minecraft.tags.TagKey;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityFluidInteraction;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.movement.LegacyFluidCurrents;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(EntityFluidInteraction.class)
abstract class EntityFluidInteractionMixin implements LegacyFluidCurrents {
	@Unique
	private static final float LEGACY_WATER_BOX_SHRINK = -0.4F;
	@Unique
	private static final double LEGACY_WATER_BOX_MARGIN = 0.001;
	@Unique
	private static final float LEGACY_LAVA_BOX_SHRINK_HORIZONTAL = 0.1F;
	@Unique
	private static final float LEGACY_LAVA_BOX_SHRINK_VERTICAL = 0.4F;
	@Unique
	private static final float LEGACY_EYE_FLUID_OFFSET = 0.11111111F;
	@Unique
	private static final float LEGACY_EYE_FLUID_TOLERANCE = LEGACY_EYE_FLUID_OFFSET * 2.0F;

	@Unique
	private @Nullable Entity rikka$entity;

	@Unique
	private boolean rikka$waterCurrentOnly;

	@Override
	public void rikka$withWaterCurrentOnly(Runnable update) {
		this.rikka$waterCurrentOnly = true;
		try {
			update.run();
		} finally {
			this.rikka$waterCurrentOnly = false;
		}
	}

	@Inject(method = "update", at = @At("HEAD"))
	private void rikka$rememberEntity(Entity entity, boolean ignoreCurrent, CallbackInfoReturnable<Boolean> callback) {
		this.rikka$entity = entity;
	}

	@WrapOperation(method = "update", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;getFluidInteractionBox()Lnet/minecraft/world/phys/AABB;"))
	private @Nullable AABB rikka$legacyWaterBox(Entity entity, Operation<AABB> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2) ? rikka$waterBox(entity) : original.call(entity);
	}

	@WrapOperation(method = "update", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;getBoundingBox()Lnet/minecraft/world/phys/AABB;"))
	private AABB rikka$legacyFluidHeightBase(Entity entity, Operation<AABB> original) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_11)) {
			AABB box = entity.getFluidInteractionBox();
			if (box != null) {
				return box;
			}
		}
		return original.call(entity);
	}

	@Definition(id = "fluidTop", local = @Local(type = double.class, name = "fluidTop"))
	@Definition(id = "box", local = @Local(type = AABB.class, name = "box"))
	@Definition(id = "minY", field = "Lnet/minecraft/world/phys/AABB;minY:D")
	@Expression("fluidTop < box.minY")
	@ModifyExpressionValue(method = "update", at = @At("MIXINEXTRAS:EXPRESSION"))
	private boolean rikka$legacyAnyFluidCounts(boolean belowBox) {
		return belowBox && ServerVersion.newerThan(ProtocolVersion.v1_12_2);
	}

	@WrapOperation(method = "update", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/phys/Vec3;scale(D)Lnet/minecraft/world/phys/Vec3;"))
	private Vec3 rikka$legacyUnscaledShallowCurrent(Vec3 flow, double scale, Operation<Vec3> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2) ? flow : original.call(flow, scale);
	}

	@WrapOperation(
		method = "update",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/material/FluidState;getHeight(Lnet/minecraft/world/level/BlockGetter;Lnet/minecraft/core/BlockPos;)F")
	)
	private float rikka$legacyOwnFluidHeight(FluidState fluid, BlockGetter level, BlockPos pos, Operation<Float> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_13_2) ? fluid.getOwnHeight() : original.call(fluid, level, pos);
	}

	@WrapOperation(
		method = "update",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/material/FluidState;getHeightForCamera(Lnet/minecraft/world/level/BlockGetter;Lnet/minecraft/core/BlockPos;)F")
	)
	private float rikka$legacyEyeFluidHeight(FluidState fluid, BlockGetter level, BlockPos pos, Operation<Float> original) {
		return ServerVersion.atMost(ProtocolVersion.v26_2) ? fluid.getHeight(level, pos) : original.call(fluid, level, pos);
	}

	@WrapOperation(method = "update", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;getEyeY()D"))
	private double rikka$legacyEyeFluidOffset(Entity entity, Operation<Double> original) {
		double eyeY = original.call(entity);
		return ServerVersion.between(ProtocolVersion.v1_16, ProtocolVersion.v1_20_3) ? eyeY - LEGACY_EYE_FLUID_OFFSET : eyeY;
	}

	@Definition(id = "eyeY", local = @Local(type = double.class, name = "eyeY"))
	@Definition(id = "fluidTopForCamera", local = @Local(type = double.class, name = "fluidTopForCamera"))
	@Expression("eyeY <= fluidTopForCamera")
	@ModifyExpressionValue(method = "update", at = @At("MIXINEXTRAS:EXPRESSION"))
	private boolean rikka$legacyEyeInFluid(
		boolean original,
		@Local(name = "eyeY") double eyeY,
		@Local(name = "fluidBottom") double fluidBottom,
		@Local(name = "level") BlockGetter level,
		@Local(name = "fluidState") FluidState fluidState,
		@Local(name = "mutablePos") BlockPos.MutableBlockPos mutablePos
	) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_15_2)) {
			return original;
		}
		return eyeY <= fluidBottom + (fluidState.getHeight(level, mutablePos) + LEGACY_EYE_FLUID_TOLERANCE);
	}

	@Inject(method = "isInFluid", at = @At("RETURN"), cancellable = true)
	private void rikka$legacyDirectFluidContact(TagKey<Fluid> fluid, CallbackInfoReturnable<Boolean> callback) {
		Entity entity = this.rikka$entity;
		if (entity == null) {
			return;
		}
		if (fluid == FluidTags.WATER && ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			callback.setReturnValue(rikka$touches(entity, rikka$waterBox(entity), FluidTags.WATER));
		} else if (fluid == FluidTags.LAVA && ServerVersion.atMost(ProtocolVersion.v1_15_2)) {
			AABB box = ServerVersion.atMost(ProtocolVersion.v1_13_2)
				? entity.getBoundingBox().deflate(LEGACY_LAVA_BOX_SHRINK_HORIZONTAL, LEGACY_LAVA_BOX_SHRINK_VERTICAL, LEGACY_LAVA_BOX_SHRINK_HORIZONTAL)
				: entity.getFluidInteractionBox();
			callback.setReturnValue(box != null && rikka$touches(entity, box, FluidTags.LAVA));
		}
	}

	@Inject(method = "applyCurrentTo", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyCurrents(TagKey<Fluid> fluid, Entity entity, double scale, CallbackInfo callback) {
		if (fluid == FluidTags.WATER) {
			return;
		}
		if (this.rikka$waterCurrentOnly || fluid == FluidTags.LAVA && ServerVersion.atMost(ProtocolVersion.v1_15_2)) {
			callback.cancel();
		}
	}

	@Unique
	private static AABB rikka$waterBox(Entity entity) {
		return entity.getBoundingBox().inflate(0.0, LEGACY_WATER_BOX_SHRINK, 0.0).deflate(LEGACY_WATER_BOX_MARGIN);
	}

	@Unique
	private static boolean rikka$touches(Entity entity, AABB box, TagKey<Fluid> fluid) {
		return entity.level().getBlockStatesIfLoaded(box).anyMatch(state -> state.getFluidState().is(fluid));
	}
}
