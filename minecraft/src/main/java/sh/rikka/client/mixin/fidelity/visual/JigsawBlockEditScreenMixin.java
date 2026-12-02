package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.components.CycleButton;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.inventory.JigsawBlockEditScreen;
import net.minecraft.network.chat.Component;
import net.minecraft.world.level.block.entity.JigsawBlockEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(JigsawBlockEditScreen.class)
abstract class JigsawBlockEditScreenMixin extends Screen {
	private static final int WIDGETS_AFTER_JOINT = 3;

	@Shadow
	private EditBox nameEdit;

	@Shadow
	private EditBox targetEdit;

	@Shadow
	private EditBox selectionPriorityEdit;

	@Shadow
	private EditBox placementPriorityEdit;

	@Shadow
	private CycleButton<JigsawBlockEntity.JointType> jointButton;

	private JigsawBlockEditScreenMixin(Component title) {
		super(title);
	}

	@Inject(method = "init", at = @At("RETURN"))
	private void rikka$disableUnsupportedWidgets(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_15_2)) {
			this.nameEdit.active = false;
			this.jointButton.active = false;
			int joint = this.children().indexOf(this.jointButton);
			for (int offset = 1; offset <= WIDGETS_AFTER_JOINT; offset++) {
				((AbstractWidget) this.children().get(joint + offset)).active = false;
			}
		}

		if (ServerVersion.atMost(ProtocolVersion.v1_20_2)) {
			this.selectionPriorityEdit.active = false;
			this.placementPriorityEdit.active = false;
		}
	}

	@Inject(method = "extractRenderState", at = @At("HEAD"))
	private void rikka$mirrorTarget(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float a, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_15_2)) {
			this.nameEdit.setValue(this.targetEdit.getValue());
		}
	}
}
