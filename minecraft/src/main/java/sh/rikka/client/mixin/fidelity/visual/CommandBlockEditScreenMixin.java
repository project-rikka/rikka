package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.gui.components.CycleButton;
import net.minecraft.client.gui.screens.inventory.CommandBlockEditScreen;
import net.minecraft.world.level.block.entity.CommandBlockEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(CommandBlockEditScreen.class)
abstract class CommandBlockEditScreenMixin {
	@Shadow
	private CycleButton<CommandBlockEntity.Mode> modeButton;

	@Shadow
	private CycleButton<Boolean> conditionalButton;

	@Shadow
	private CycleButton<Boolean> autoexecButton;

	@Shadow
	public abstract void updateGui();

	@Inject(method = "init", at = @At("TAIL"))
	private void rikka$hideModernControls(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			this.modeButton.visible = false;
			this.conditionalButton.visible = false;
			this.autoexecButton.visible = false;
			this.updateGui();
		}
	}
}
