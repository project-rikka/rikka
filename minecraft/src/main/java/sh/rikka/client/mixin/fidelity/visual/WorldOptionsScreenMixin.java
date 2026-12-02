package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.screens.WorldOptionsScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(WorldOptionsScreen.class)
abstract class WorldOptionsScreenMixin {
	@ModifyReturnValue(method = "createGameRulesButton", at = @At("RETURN"))
	private Button rikka$disableGameRules(Button button) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_11)) {
			button.active = false;
		}

		return button;
	}
}
