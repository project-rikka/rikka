package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.gui.components.CommandSuggestions;
import net.minecraft.client.gui.screens.inventory.AbstractCommandBlockEditScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(AbstractCommandBlockEditScreen.class)
abstract class AbstractCommandBlockEditScreenMixin {
	@WrapOperation(
		method = {"init", "resize", "onEdited"},
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/CommandSuggestions;updateCommandInfo()V")
	)
	private void rikka$noCompletionBeforeBrigadier(CommandSuggestions suggestions, Operation<Void> original) {
		if (ServerVersion.atLeast(ProtocolVersion.v1_13)) {
			original.call(suggestions);
		}
	}
}
