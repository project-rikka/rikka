package sh.rikka.client.mixin.fidelity.visual;

import net.minecraft.client.resources.language.LanguageManager;
import net.minecraft.server.packs.resources.ResourceManager;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.visual.LegacyUnicodeFont;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(LanguageManager.class)
abstract class LanguageManagerMixin {
	@Inject(method = "onResourceManagerReload", at = @At("RETURN"))
	private void rikka$refreshUnicodeFont(ResourceManager resourceManager, CallbackInfo callback) {
		if (ServerVersion.isTranslated()) {
			LegacyUnicodeFont.refresh();
		}
	}
}
