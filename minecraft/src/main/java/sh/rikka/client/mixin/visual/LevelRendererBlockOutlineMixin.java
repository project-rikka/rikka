package sh.rikka.client.mixin.visual;

import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.renderer.LevelRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.state.level.LevelRenderState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.mods.visual.VisualHooks;

@Mixin(LevelRenderer.class)
abstract class LevelRendererBlockOutlineMixin {
	@Inject(method = "submitBlockOutline", at = @At("HEAD"), cancellable = true)
	private void rikka$blockOverlay(PoseStack poseStack, SubmitNodeCollector collector, LevelRenderState levelState, CallbackInfo callback) {
		if (VisualHooks.submitBlockOutline(levelState, collector)) {
			callback.cancel();
		}
	}
}
