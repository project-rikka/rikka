package sh.rikka.client.mixin.visual;

import net.minecraft.client.DeltaTracker;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.Hud;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.mods.visual.VisualHooks;

@Mixin(Hud.class)
abstract class HudDamageTintMixin {
	@Inject(method = "extractCameraOverlays", at = @At("HEAD"))
	private void rikka$damageTint(GuiGraphicsExtractor graphics, DeltaTracker deltaTracker, CallbackInfo callback) {
		VisualHooks.drawDamageTint(graphics, deltaTracker);
	}
}
