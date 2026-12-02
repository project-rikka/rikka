package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.CycleButton;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.inventory.StructureBlockEditScreen;
import net.minecraft.network.chat.Component;
import net.minecraft.world.level.block.state.properties.StructureMode;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(StructureBlockEditScreen.class)
abstract class StructureBlockEditScreenMixin {
	private static final int LEGACY_NAME_LENGTH = 64;

	@Shadow
	private EditBox nameEdit;

	@Shadow
	private CycleButton<Boolean> strictButton;

	@Shadow
	@Final
	private static Component STRICT_LABEL;

	@Inject(method = "init", at = @At("TAIL"))
	private void rikka$legacyNameLength(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_18_2)) {
			this.nameEdit.setMaxLength(LEGACY_NAME_LENGTH);
		}
	}

	@Inject(method = "updateMode", at = @At("RETURN"))
	private void rikka$hideStrictButton(StructureMode mode, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_21_4)) {
			this.strictButton.visible = false;
		}
	}

	@WrapWithCondition(
		method = "extractRenderState",
		at = @At(
			value = "INVOKE",
			target = "Lnet/minecraft/client/gui/GuiGraphicsExtractor;text(Lnet/minecraft/client/gui/Font;Lnet/minecraft/network/chat/Component;III)V"
		)
	)
	private boolean rikka$hideStrictLabel(GuiGraphicsExtractor graphics, Font font, Component text, int x, int y, int color) {
		return text != STRICT_LABEL || ServerVersion.newerThan(ProtocolVersion.v1_21_4);
	}
}
