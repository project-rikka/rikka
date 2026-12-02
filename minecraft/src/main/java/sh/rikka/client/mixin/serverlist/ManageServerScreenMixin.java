package sh.rikka.client.mixin.serverlist;

import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.ManageServerScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.ui.serverlist.VersionButtons;

@Mixin(ManageServerScreen.class)
abstract class ManageServerScreenMixin extends Screen {
	@Shadow
	@Final
	private ServerData serverData;

	@Shadow
	private EditBox nameEdit;

	@Shadow
	private EditBox ipEdit;

	private ManageServerScreenMixin(Component title) {
		super(title);
	}

	@Inject(method = "init", at = @At("TAIL"))
	private void rikka$addVersionButton(CallbackInfo callback) {
		addRenderableWidget(VersionButtons.forServer(this, this.serverData, this::rikka$keepFields));
	}

	@Unique
	private void rikka$keepFields() {
		this.serverData.name = this.nameEdit.getValue();
		this.serverData.ip = this.ipEdit.getValue();
	}
}
