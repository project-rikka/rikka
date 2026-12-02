package sh.rikka.client.mixin.fidelity.visual;

import net.minecraft.client.renderer.debug.GameTestBlockHighlightRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.visual.GameTestMarkers;

@Mixin(GameTestBlockHighlightRenderer.class)
abstract class GameTestBlockHighlightRendererMixin {
	@Inject(method = "emitGizmos", at = @At("TAIL"))
	private void rikka$emitLegacyMarkers(CallbackInfo callback) {
		GameTestMarkers.emit();
	}

	@Inject(method = "clear", at = @At("TAIL"))
	private void rikka$clearLegacyMarkers(CallbackInfo callback) {
		GameTestMarkers.clear();
	}
}
