package sh.rikka.client.mixin.camera;

import net.minecraft.client.renderer.GameRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;
import sh.rikka.client.mods.camera.CameraHooks;

@Mixin(GameRenderer.class)
abstract class HurtCamMixin {
	private static final String ROTATE = "Lcom/mojang/blaze3d/vertex/PoseStack;rotateDegrees(Lcom/mojang/math/Axis;F)V";

	@ModifyArg(method = "bobHurt", at = @At(value = "INVOKE", target = ROTATE, ordinal = 0), index = 1)
	private float rikka$deathTilt(float degrees) {
		return CameraHooks.deathTilt(degrees);
	}

	@ModifyArg(method = "bobHurt", at = @At(value = "INVOKE", target = ROTATE, ordinal = 1), index = 1)
	private float rikka$hurtDirectionBefore(float degrees) {
		return CameraHooks.hurtDirection(degrees);
	}

	@ModifyArg(method = "bobHurt", at = @At(value = "INVOKE", target = ROTATE, ordinal = 2), index = 1)
	private float rikka$hurtTilt(float degrees) {
		return CameraHooks.hurtTilt(degrees);
	}

	@ModifyArg(method = "bobHurt", at = @At(value = "INVOKE", target = ROTATE, ordinal = 3), index = 1)
	private float rikka$hurtDirectionAfter(float degrees) {
		return CameraHooks.hurtDirection(degrees);
	}
}
