package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.gui.components.CommandSuggestions;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.ChatScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyArg;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.world.ChatLength;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ChatScreen.class)
abstract class ChatScreenMixin {
	@Shadow
	protected EditBox input;

	@Shadow
	protected String initial;

	@Shadow
	protected boolean isDraft;

	@Shadow
	private CommandSuggestions commandSuggestions;

	@WrapWithCondition(method = "init", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/EditBox;setValue(Ljava/lang/String;)V"))
	private boolean rikka$deferInitialText(EditBox input, String value) {
		return ServerVersion.newerThan(ProtocolVersion.v1_12_2);
	}

	@Inject(method = "init", at = @At("RETURN"))
	private void rikka$legacyInput(CallbackInfo callback) {
		if (ServerVersion.isTranslated()) {
			this.input.setMaxLength(ChatLength.limit());
		}

		if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			boolean draft = this.isDraft;
			this.input.setValue(this.initial);
			this.isDraft = draft;
			if (this.rikka$keepsAutomaticCompletion()) {
				this.commandSuggestions.updateCommandInfo();
			}
		}
	}

	@ModifyArg(
		method = "onEdited",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/CommandSuggestions;setAllowSuggestions(Z)V"),
		index = 0
	)
	private boolean rikka$allowSuggestions(boolean allow) {
		return this.rikka$keepsAutomaticCompletion() || !this.input.getValue().isEmpty();
	}

	@WrapWithCondition(
		method = "onEdited",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/CommandSuggestions;updateCommandInfo()V")
	)
	private boolean rikka$completeOnRequest(CommandSuggestions suggestions) {
		return this.rikka$keepsAutomaticCompletion();
	}

	@Unique
	private boolean rikka$keepsAutomaticCompletion() {
		return ServerVersion.newerThan(ProtocolVersion.v1_12_2) || !this.input.getValue().startsWith("/");
	}
}
