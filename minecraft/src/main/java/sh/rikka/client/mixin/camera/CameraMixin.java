package sh.rikka.client.mixin.camera;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.sugar.Local;
import net.minecraft.client.Camera;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.Level;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.visual.LegacyCamera;
import sh.rikka.client.mods.animation.AnimationHooks;
import sh.rikka.client.mods.camera.CameraHooks;

@Mixin(Camera.class)
abstract class CameraMixin {
	@Shadow
	private @Nullable Level level;
	@Shadow
	private @Nullable Entity entity;
	@Shadow
	private float eyeHeight;
	@Shadow
	private float eyeHeightOld;

	@Inject(method = "tick", at = @At("RETURN"))
	private void rikka$sneakEyeHeight(CallbackInfo callback) {
		if (this.level != null && this.entity != null) {
			this.eyeHeight = AnimationHooks.eyeHeight(this.entity, this.eyeHeightOld, this.eyeHeight);
		}
	}

	@ModifyExpressionValue(
		method = "alignWithEntity",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;getViewYRot(F)F")
	)
	private float rikka$viewYRot(float vanilla, @Local(argsOnly = true) float partialTicks) {
		return CameraHooks.viewYRot(this.entity, LegacyCamera.yaw(this.entity, partialTicks, vanilla));
	}

	@ModifyExpressionValue(
		method = "alignWithEntity",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/Entity;getViewXRot(F)F")
	)
	private float rikka$viewXRot(float vanilla, @Local(argsOnly = true) float partialTicks) {
		return CameraHooks.viewXRot(this.entity, LegacyCamera.pitch(this.entity, partialTicks, vanilla));
	}

	@ModifyExpressionValue(method = "alignWithEntity", at = @At(value = "INVOKE", target = "Lnet/minecraft/util/Mth;lerp(FFF)F"))
	private float rikka$eyeHeight(float smoothed) {
		return LegacyCamera.followsEyeHeightInstantly() && !AnimationHooks.animatesSneakCamera() ? this.entity.getEyeHeight() : smoothed;
	}

	@ModifyExpressionValue(method = "alignWithEntity", at = @At(value = "CONSTANT", args = "floatValue=0.15F"))
	private float rikka$sleepingLift(float lift) {
		return LegacyCamera.sleepingLift(lift);
	}

	@ModifyReturnValue(method = "calculateFov", at = @At("RETURN"))
	private float rikka$fov(float vanilla) {
		return CameraHooks.fov(vanilla);
	}
}
