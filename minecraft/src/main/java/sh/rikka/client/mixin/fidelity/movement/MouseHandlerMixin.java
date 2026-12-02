package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.Minecraft;
import net.minecraft.client.MouseHandler;
import net.minecraft.client.OptionInstance;
import net.minecraft.util.SmoothDouble;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.movement.LegacyCinematicCamera;
import sh.rikka.client.fidelity.movement.LegacyMouseSensitivity;
import sh.rikka.client.fidelity.movement.LegacyTurn;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(MouseHandler.class)
abstract class MouseHandlerMixin {
	@Shadow
	@Final
	private Minecraft minecraft;

	@Shadow
	private double accumulatedDX;

	@Shadow
	private double accumulatedDY;

	@WrapOperation(method = "turnPlayer", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/OptionInstance;get()Ljava/lang/Object;", ordinal = 0))
	private Object rikka$legacySensitivitySteps(OptionInstance<?> option, Operation<Object> original) {
		Object sensitivity = original.call(option);
		if (sensitivity instanceof Double value && ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return LegacyMouseSensitivity.sliderValue(value);
		}
		return sensitivity;
	}

	@WrapOperation(method = "turnPlayer", at = @At(value = "INVOKE", target = "Lnet/minecraft/util/SmoothDouble;getNewDeltaValue(DD)D", ordinal = 0))
	private double rikka$legacyCinematicYaw(SmoothDouble smoother, double target, double time, Operation<Double> original) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_12_2) || this.minecraft.player == null) {
			return original.call(smoother, target, time);
		}
		float partialTicks = this.minecraft.getDeltaTracker().getGameTimeDeltaPartialTick(true);
		LegacyCinematicCamera.frame(
			this.accumulatedDX,
			this.accumulatedDY,
			LegacyTurn.legacyGain(),
			LegacyTurn.modernGain(),
			this.minecraft.player.tickCount,
			partialTicks
		);
		return LegacyCinematicCamera.reportedYaw();
	}

	@WrapOperation(method = "turnPlayer", at = @At(value = "INVOKE", target = "Lnet/minecraft/util/SmoothDouble;getNewDeltaValue(DD)D", ordinal = 1))
	private double rikka$legacyCinematicPitch(SmoothDouble smoother, double target, double time, Operation<Double> original) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_12_2) || this.minecraft.player == null) {
			return original.call(smoother, target, time);
		}
		return LegacyCinematicCamera.reportedPitch();
	}
}
