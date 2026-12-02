package sh.rikka.client.mixin.serverlist;

import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.multiplayer.JoinMultiplayerScreen;
import net.minecraft.client.gui.screens.multiplayer.ServerSelectionList;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.ServerVersionPin;
import sh.rikka.client.ui.serverlist.VersionButtons;

@Mixin(JoinMultiplayerScreen.class)
abstract class JoinMultiplayerScreenMixin extends Screen {
	@Shadow
	protected ServerSelectionList serverSelectionList;

	@Shadow
	private ServerData editingServer;

	private JoinMultiplayerScreenMixin(Component title) {
		super(title);
	}

	@Inject(method = "init", at = @At("TAIL"))
	private void rikka$addVersionButton(CallbackInfo callback) {
		addRenderableWidget(VersionButtons.forDefault(this));
	}

	@Inject(method = "editServerCallback", at = @At("HEAD"))
	private void rikka$keepEditedVersion(boolean result, CallbackInfo callback) {
		if (result && this.serverSelectionList.getSelected() instanceof ServerSelectionList.OnlineServerEntry entry) {
			((ServerVersionPin) entry.getServerData()).rikka$setChoice(((ServerVersionPin) this.editingServer).rikka$choice());
		}
	}
}
