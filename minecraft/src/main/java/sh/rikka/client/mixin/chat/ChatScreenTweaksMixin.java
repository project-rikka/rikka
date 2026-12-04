package sh.rikka.client.mixin.chat;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.ChatScreen;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.util.ARGB;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyArg;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.mods.chat.ChatHooks;

@Mixin(ChatScreen.class)
abstract class ChatScreenTweaksMixin {
	private static final String CHAT_RENDER = "Lnet/minecraft/client/gui/components/ChatComponent;extractRenderState(Lnet/minecraft/client/gui/GuiGraphicsExtractor;Lnet/minecraft/client/gui/Font;IIILnet/minecraft/client/gui/components/ChatComponent$DisplayMode;Z)V";

	@Unique
	private float rikka$focus = 1.0F;

	@Inject(method = "mouseClicked", at = @At("RETURN"), cancellable = true)
	private void rikka$copyMessage(MouseButtonEvent event, boolean doubleClick, CallbackInfoReturnable<Boolean> callback) {
		if (!callback.getReturnValueZ() && ChatHooks.copy(event)) {
			callback.setReturnValue(true);
		}
	}

	@Inject(method = "extractRenderState", at = @At("HEAD"))
	private void rikka$slideIn(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float a, CallbackInfo callback) {
		this.rikka$focus = ChatHooks.inputFocus();
		graphics.pose().pushMatrix();
		graphics.pose().translate(0.0F, ChatHooks.inputSlide(this.rikka$focus));
	}

	@Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = CHAT_RENDER))
	private void rikka$leaveSlide(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float a, CallbackInfo callback) {
		graphics.pose().popMatrix();
	}

	@Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = CHAT_RENDER, shift = At.Shift.AFTER))
	private void rikka$resumeSlide(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float a, CallbackInfo callback) {
		graphics.pose().pushMatrix();
		graphics.pose().translate(0.0F, ChatHooks.inputSlide(this.rikka$focus));
	}

	@Inject(method = "extractRenderState", at = @At("TAIL"))
	private void rikka$endSlide(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float a, CallbackInfo callback) {
		graphics.pose().popMatrix();
	}

	@ModifyArg(
		method = "extractRenderState",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/GuiGraphicsExtractor;fill(IIIII)V"),
		index = 4
	)
	private int rikka$fadeInput(int color) {
		return ARGB.multiplyAlpha(color, this.rikka$focus);
	}
}
