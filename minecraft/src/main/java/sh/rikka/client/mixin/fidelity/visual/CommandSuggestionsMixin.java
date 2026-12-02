package sh.rikka.client.mixin.fidelity.visual;

import com.mojang.blaze3d.platform.InputConstants;
import com.mojang.brigadier.suggestion.Suggestions;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.List;
import java.util.concurrent.CompletableFuture;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.CommandSuggestions;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.network.chat.Style;
import net.minecraft.util.FormattedCharSequence;
import org.jspecify.annotations.Nullable;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.world.LegacyTabComplete;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(CommandSuggestions.class)
abstract class CommandSuggestionsMixin {
	@Shadow
	private CommandSuggestions.@Nullable SuggestionsList suggestions;

	@Shadow
	@Final
	private EditBox input;

	@Shadow
	@Final
	private List<FormattedCharSequence> commandUsage;

	@Shadow
	public abstract void updateCommandInfo();

	@Shadow
	private @Nullable CompletableFuture<Suggestions> pendingSuggestions;

	@Shadow
	public abstract void showSuggestions(boolean immediateNarration);

	@Inject(method = "formatChat", at = @At("HEAD"), cancellable = true)
	private void rikka$plainText(String text, int offset, CallbackInfoReturnable<FormattedCharSequence> callback) {
		if (this.rikka$completesOnRequestOnly()) {
			callback.setReturnValue(FormattedCharSequence.forward(text, Style.EMPTY));
		}
	}

	@Inject(method = "keyPressed", at = @At("HEAD"), cancellable = true)
	private void rikka$requestOnTab(KeyEvent event, CallbackInfoReturnable<Boolean> callback) {
		if (event.key() == InputConstants.KEY_TAB && this.suggestions == null && this.rikka$completesPlainTextOnRequest()) {
			this.rikka$requestNameCompletion();
			callback.setReturnValue(true);
			return;
		}

		if (!this.rikka$completesOnRequestOnly()) {
			return;
		}

		if (event.key() == InputConstants.KEY_TAB && this.suggestions == null) {
			this.updateCommandInfo();
		} else if (this.suggestions != null) {
			if (this.suggestions.keyPressed(event)) {
				callback.setReturnValue(true);
				return;
			}

			this.input.setSuggestion(null);
			this.suggestions = null;
		}
	}

	@Inject(method = "extractRenderState(Lnet/minecraft/client/gui/GuiGraphicsExtractor;II)V", at = @At("HEAD"))
	private void rikka$hideUsage(GuiGraphicsExtractor graphics, int mouseX, int mouseY, CallbackInfo callback) {
		if (this.rikka$completesOnRequestOnly()) {
			this.commandUsage.clear();
		}
	}

	@Unique
	private boolean rikka$completesPlainTextOnRequest() {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2) && !this.input.getValue().startsWith("/");
	}

	@Unique
	private void rikka$requestNameCompletion() {
		String beforeCursor = this.input.getValue().substring(0, this.input.getCursorPosition());
		CompletableFuture<Suggestions> request = LegacyTabComplete.request(beforeCursor);
		if (request == null) {
			return;
		}

		this.pendingSuggestions = request;
		request.thenAccept(reply -> {
			String current = this.input.getValue().substring(0, this.input.getCursorPosition());
			if (this.pendingSuggestions == request && current.equals(beforeCursor)) {
				this.showSuggestions(true);
			}
		});
	}

	@Unique
	private boolean rikka$completesOnRequestOnly() {
		return ServerVersion.atMost(ProtocolVersion.v1_12_2);
	}
}
