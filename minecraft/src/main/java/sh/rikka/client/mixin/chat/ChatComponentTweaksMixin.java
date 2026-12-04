package sh.rikka.client.mixin.chat;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.multiplayer.chat.GuiMessage;
import net.minecraft.client.multiplayer.chat.GuiMessageSource;
import net.minecraft.client.multiplayer.chat.GuiMessageTag;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MessageSignature;
import net.minecraft.util.FormattedCharSequence;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Constant;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyConstant;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.mods.chat.ChatHooks;

@Mixin(ChatComponent.class)
abstract class ChatComponentTweaksMixin {
	private static final String PUBLIC_RENDER = "extractRenderState(Lnet/minecraft/client/gui/GuiGraphicsExtractor;Lnet/minecraft/client/gui/Font;IIILnet/minecraft/client/gui/components/ChatComponent$DisplayMode;Z)V";
	private static final String PRIVATE_RENDER = "extractRenderState(Lnet/minecraft/client/gui/components/ChatComponent$ChatGraphicsAccess;IILnet/minecraft/client/gui/components/ChatComponent$DisplayMode;)V";
	private static final int VANILLA_LIMIT = 100;

	@Inject(method = "addMessage", at = @At("HEAD"), cancellable = true)
	private void rikka$intake(
		Component contents, @Nullable MessageSignature signature, GuiMessageSource source, @Nullable GuiMessageTag tag, CallbackInfo callback
	) {
		if (ChatHooks.adding((ChatComponent) (Object) this, contents, signature, source, tag)) {
			callback.cancel();
		}
	}

	@Inject(method = "addMessage", at = @At("RETURN"))
	private void rikka$intaken(
		Component contents, @Nullable MessageSignature signature, GuiMessageSource source, @Nullable GuiMessageTag tag, CallbackInfo callback
	) {
		ChatHooks.added();
	}

	@Inject(method = "addMessageToDisplayQueue", at = @At("HEAD"))
	private void rikka$queue(GuiMessage message, CallbackInfo callback) {
		ChatHooks.queued(message);
	}

	@Inject(method = "addMessageToDisplayQueue", at = @At("RETURN"))
	private void rikka$queued(GuiMessage message, CallbackInfo callback) {
		ChatHooks.queuedDone((ChatComponent) (Object) this, message);
	}

	@WrapOperation(
		method = "addMessageToDisplayQueue",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/chat/GuiMessage;splitLines(Lnet/minecraft/client/gui/Font;I)Ljava/util/List;")
	)
	private List<FormattedCharSequence> rikka$split(GuiMessage message, Font font, int maxWidth, Operation<List<FormattedCharSequence>> original) {
		return ChatHooks.finish(original.call(ChatHooks.shown(message), font, ChatHooks.textWidth(message, maxWidth)));
	}

	@ModifyConstant(method = "addMessageToDisplayQueue", constant = @Constant(intValue = VANILLA_LIMIT))
	private int rikka$lineLimit(int vanilla) {
		return ChatHooks.lineLimit(vanilla);
	}

	@ModifyConstant(method = "addMessageToQueue", constant = @Constant(intValue = VANILLA_LIMIT))
	private int rikka$messageLimit(int vanilla) {
		return ChatHooks.lineLimit(vanilla);
	}

	@ModifyConstant(method = "addRecentChat", constant = @Constant(intValue = VANILLA_LIMIT))
	private int rikka$sentLimit(int vanilla) {
		return ChatHooks.sentLimit(vanilla);
	}

	@Inject(method = PRIVATE_RENDER, at = @At("HEAD"), cancellable = true)
	private void rikka$render(
		ChatComponent.ChatGraphicsAccess graphics, int screenHeight, int ticks, ChatComponent.DisplayMode displayMode, CallbackInfo callback
	) {
		if (ChatHooks.render((ChatComponent) (Object) this, graphics, screenHeight, ticks, displayMode)) {
			callback.cancel();
		}
	}

	@Inject(method = PUBLIC_RENDER, at = @At("HEAD"))
	private void rikka$frameBegin(
		GuiGraphicsExtractor graphics, Font font, int ticks, int mouseX, int mouseY, ChatComponent.DisplayMode displayMode,
		boolean changeCursorOnInsertions, CallbackInfo callback
	) {
		ChatHooks.frameBegin(graphics, mouseX, mouseY);
	}

	@Inject(method = PUBLIC_RENDER, at = @At("RETURN"))
	private void rikka$frameEnd(
		GuiGraphicsExtractor graphics, Font font, int ticks, int mouseX, int mouseY, ChatComponent.DisplayMode displayMode,
		boolean changeCursorOnInsertions, CallbackInfo callback
	) {
		ChatHooks.frameEnd();
	}
}
