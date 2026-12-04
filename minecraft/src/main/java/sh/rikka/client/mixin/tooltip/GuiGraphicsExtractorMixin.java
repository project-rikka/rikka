package sh.rikka.client.mixin.tooltip;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipPositioner;
import org.joml.Matrix3x2fStack;
import org.joml.Vector2ic;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyVariable;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.mods.tooltip.TooltipHooks;

@Mixin(GuiGraphicsExtractor.class)
abstract class GuiGraphicsExtractorMixin {
	@Shadow
	public abstract Matrix3x2fStack pose();

	@Shadow
	public abstract int guiWidth();

	@ModifyVariable(method = "tooltip", at = @At("HEAD"), argsOnly = true)
	private List<ClientTooltipComponent> rikka$wrapLines(List<ClientTooltipComponent> lines, @Local(argsOnly = true) Font font) {
		return TooltipHooks.lines(font, lines, guiWidth());
	}

	@WrapOperation(
		method = "tooltip",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/gui/screens/inventory/tooltip/ClientTooltipPositioner;positionTooltip(IIIIII)Lorg/joml/Vector2ic;"
		)
	)
	private Vector2ic rikka$scrollPosition(
		ClientTooltipPositioner positioner,
		int screenWidth,
		int screenHeight,
		int x,
		int y,
		int width,
		int height,
		Operation<Vector2ic> original,
		@Local(argsOnly = true) List<ClientTooltipComponent> lines
	) {
		Vector2ic vanilla = original.call(positioner, screenWidth, screenHeight, x, y, width, height);
		return TooltipHooks.place(vanilla, width, height, screenWidth, screenHeight, lines);
	}

	@Inject(
		method = "tooltip",
		at = @At(value = "INVOKE", target = "Lorg/joml/Matrix3x2fStack;pushMatrix()Lorg/joml/Matrix3x2fStack;", shift = At.Shift.AFTER)
	)
	private void rikka$scrollSubpixel(CallbackInfo callback) {
		TooltipHooks.translate(pose());
	}
}
