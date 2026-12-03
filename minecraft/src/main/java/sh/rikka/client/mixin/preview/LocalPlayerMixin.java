package sh.rikka.client.mixin.preview;

import net.minecraft.client.player.LocalPlayer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.mods.preview.PreviewHooks;

@Mixin(LocalPlayer.class)
abstract class LocalPlayerMixin {
	@Inject(method = "clientSideCloseContainer", at = @At("HEAD"))
	private void rikka$containerClosing(CallbackInfo callback) {
		PreviewHooks.closing(((LocalPlayer) (Object) this).containerMenu);
	}
}
