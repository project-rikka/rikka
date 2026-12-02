package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(targets = "net.minecraft.client.gui.screens.debug.GameModeSwitcherScreen$GameModeIcon")
abstract class GameModeIconMixin {
	private static final int LEGACY_MODES = 3;

	@Inject(method = "getNext", at = @At("HEAD"), cancellable = true)
	private void rikka$skipSpectator(CallbackInfoReturnable<Object> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			Enum<?> icon = (Enum<?>) (Object) this;
			callback.setReturnValue(icon.getDeclaringClass().getEnumConstants()[(icon.ordinal() + 1) % LEGACY_MODES]);
		}
	}
}
