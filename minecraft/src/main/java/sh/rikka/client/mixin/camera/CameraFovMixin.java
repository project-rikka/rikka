package sh.rikka.client.mixin.camera;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import net.minecraft.client.Camera;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.mods.camera.CameraHooks;

@Mixin(Camera.class)
abstract class CameraFovMixin {
	@ModifyExpressionValue(
		method = "calculateFov",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/OptionInstance;get()Ljava/lang/Object;")
	)
	private Object rikka$baseFov(Object vanilla) {
		return CameraHooks.baseFov((Integer) vanilla);
	}

	@ModifyExpressionValue(method = "tickFov", at = @At(value = "CONSTANT", args = "floatValue=0.5F"))
	private float rikka$fovApproach(float vanilla) {
		return CameraHooks.fovApproach(vanilla);
	}

	@ModifyExpressionValue(
		method = "modifyFovBasedOnDeathOrFluid",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/util/Mth;lerp(FFF)F")
	)
	private float rikka$fluidFov(float vanilla) {
		return CameraHooks.fluidFov(vanilla);
	}
}
