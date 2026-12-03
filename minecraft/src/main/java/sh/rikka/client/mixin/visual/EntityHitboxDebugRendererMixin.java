package sh.rikka.client.mixin.visual;

import net.minecraft.client.renderer.culling.Frustum;
import net.minecraft.client.renderer.debug.EntityHitboxDebugRenderer;
import net.minecraft.util.debug.DebugValueAccess;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.mods.visual.VisualHooks;

@Mixin(EntityHitboxDebugRenderer.class)
abstract class EntityHitboxDebugRendererMixin {
	@Inject(method = "emitGizmos", at = @At("HEAD"), cancellable = true)
	private void rikka$hitboxes(
		double camX,
		double camY,
		double camZ,
		DebugValueAccess debugValues,
		Frustum frustum,
		float partialTicks,
		CallbackInfo callback
	) {
		if (VisualHooks.replacesEntityHitboxes()) {
			callback.cancel();
		}
	}
}
