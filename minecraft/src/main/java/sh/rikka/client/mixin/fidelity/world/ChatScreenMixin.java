package sh.rikka.client.mixin.fidelity.world;

import net.minecraft.client.gui.screens.ChatScreen;
import net.minecraft.client.input.KeyEvent;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.world.TabCompletion;

@Mixin(ChatScreen.class)
abstract class ChatScreenMixin {
	@Inject(method = "keyPressed", at = @At("HEAD"))
	private void rikka$requestCompletionOnTab(KeyEvent event, CallbackInfoReturnable<Boolean> callback) {
		if (TabCompletion.onlyOnTab() && event.isCycleFocus()) {
			TabCompletion.release();
		}
	}

	@Inject(method = "removed", at = @At("HEAD"))
	private void rikka$forgetHeldRequest(CallbackInfo callback) {
		TabCompletion.discard();
	}
}
