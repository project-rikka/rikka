package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import net.minecraft.client.renderer.MapRenderer;
import net.minecraft.resources.Identifier;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.visual.LegacyMapDecorations;

@Mixin(MapRenderer.class)
abstract class MapRendererMixin {
	@ModifyExpressionValue(
		method = "extractDecorationRenderState",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/world/level/saveddata/maps/MapDecoration;getSpriteLocation()Lnet/minecraft/resources/Identifier;")
	)
	private Identifier rikka$legacySprite(Identifier sprite) {
		return LegacyMapDecorations.sprite(sprite);
	}
}
