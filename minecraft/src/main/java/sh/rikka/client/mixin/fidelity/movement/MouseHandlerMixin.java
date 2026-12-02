package sh.rikka.client.mixin.fidelity.movement;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.MouseHandler;
import net.minecraft.client.OptionInstance;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.movement.LegacyMouseSensitivity;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(MouseHandler.class)
abstract class MouseHandlerMixin {
	@WrapOperation(method = "turnPlayer", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/OptionInstance;get()Ljava/lang/Object;", ordinal = 0))
	private Object rikka$legacySensitivitySteps(OptionInstance<?> option, Operation<Object> original) {
		Object sensitivity = original.call(option);
		if (sensitivity instanceof Double value && ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			return LegacyMouseSensitivity.sliderValue(value);
		}
		return sensitivity;
	}
}
