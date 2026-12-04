package sh.rikka.client.mixin.vanillahud;

import com.llamalad7.mixinextras.injector.wrapmethod.WrapMethod;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import net.minecraft.client.gui.ActiveTextCollector;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.ChatComponent;
import org.spongepowered.asm.mixin.Mixin;
import sh.rikka.client.mods.vanillahud.VanillaHudHooks;

@Mixin(ChatComponent.class)
abstract class ChatPlacementMixin {
	@WrapMethod(
		method = "extractRenderState(Lnet/minecraft/client/gui/GuiGraphicsExtractor;Lnet/minecraft/client/gui/Font;IIILnet/minecraft/client/gui/components/ChatComponent$DisplayMode;Z)V"
	)
	private void rikka$place(
		GuiGraphicsExtractor graphics,
		Font font,
		int ticks,
		int mouseX,
		int mouseY,
		ChatComponent.DisplayMode displayMode,
		boolean changeCursorOnInsertions,
		Operation<Void> original
	) {
		VanillaHudHooks.chat(
			graphics,
			(ChatComponent) (Object) this,
			displayMode,
			mode -> original.call(graphics, font, ticks, mouseX, mouseY, mode, changeCursorOnInsertions)
		);
	}

	@WrapMethod(method = "captureClickableText")
	private void rikka$placeClicks(
		ActiveTextCollector collector, int screenHeight, int ticks, ChatComponent.DisplayMode displayMode, Operation<Void> original
	) {
		VanillaHudHooks.chatClicks(collector, () -> original.call(collector, screenHeight, ticks, displayMode));
	}
}
