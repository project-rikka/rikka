package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(targets = "net.minecraft.client.gui.screens.inventory.StructureBlockEditScreen$1")
abstract class StructureBlockNameEditMixin {
	@ModifyExpressionValue(
		method = "charTyped",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/gui/screens/inventory/StructureBlockEditScreen;access$000(Lnet/minecraft/client/gui/screens/inventory/StructureBlockEditScreen;Ljava/lang/String;II)Z"
		)
	)
	private boolean rikka$anyCharacter(boolean valid) {
		return valid || ServerVersion.atMost(ProtocolVersion.v1_12_2);
	}
}
