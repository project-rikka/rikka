package sh.rikka.client.mixin.serverlist;

import net.minecraft.client.gui.screens.ManageServerScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.ui.serverlist.VersionSlider;

@Mixin(ManageServerScreen.class)
abstract class ManageServerScreenMixin extends Screen {
	@Shadow
	@Final
	private ServerData serverData;

	private ManageServerScreenMixin(Component title) {
		super(title);
	}

	@Inject(method = "init", at = @At("TAIL"))
	private void rikka$addVersionSlider(CallbackInfo callback) {
		addRenderableWidget(VersionSlider.forServer(this, this.serverData));
	}
}
