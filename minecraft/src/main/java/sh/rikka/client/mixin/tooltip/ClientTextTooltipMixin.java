package sh.rikka.client.mixin.tooltip;

import net.minecraft.client.gui.screens.inventory.tooltip.ClientTextTooltip;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;
import sh.rikka.client.mods.tooltip.TooltipHooks;

@Mixin(ClientTextTooltip.class)
abstract class ClientTextTooltipMixin {
	@ModifyArg(
		method = "extractText",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/gui/GuiGraphicsExtractor;text(Lnet/minecraft/client/gui/Font;Lnet/minecraft/util/FormattedCharSequence;IIIZ)V"
		),
		index = 5
	)
	private boolean rikka$textShadow(boolean shadow) {
		return TooltipHooks.textShadow(shadow);
	}
}
