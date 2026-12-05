package sh.rikka.client.mixin.input;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import java.util.function.BooleanSupplier;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.ToggleKeyMapping;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.mods.mechanic.MechanicHooks;

@Mixin(ToggleKeyMapping.class)
abstract class ToggleKeyMappingMixin {
	@WrapOperation(
		method = {"shouldSetOnIngameFocus", "setDown", "release", "shouldRestoreStateOnScreenClosed"},
		at = @At(value = "INVOKE", target = "Ljava/util/function/BooleanSupplier;getAsBoolean()Z")
	)
	private boolean rikka$needsToggle(BooleanSupplier needsToggle, Operation<Boolean> original) {
		return MechanicHooks.needsToggle((KeyMapping) (Object) this, original.call(needsToggle));
	}
}
