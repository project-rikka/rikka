package sh.rikka.client.mixin.fidelity.visual;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import java.util.List;
import net.minecraft.client.gui.screens.debug.GameModeSwitcherScreen;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.protocol.Packet;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.visual.GameModeCommands;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(GameModeSwitcherScreen.class)
abstract class GameModeSwitcherScreenMixin {
	private static final int SLOT_STRIDE = 31;
	private static final int SLOT_GAP = 5;

	@Shadow
	@Final
	private List<GameModeSwitcherScreen.GameModeSlot> slots;

	@Inject(method = "init", at = @At("TAIL"))
	private void rikka$dropSpectator(CallbackInfo callback) {
		if (!ServerVersion.atMost(ProtocolVersion.v1_7_6)) {
			return;
		}

		this.slots.removeLast();
		GameModeSwitcherScreen screen = (GameModeSwitcherScreen) (Object) this;
		int left = screen.width / 2 - (this.slots.size() * SLOT_STRIDE - SLOT_GAP) / 2;
		for (int i = 0; i < this.slots.size(); i++) {
			this.slots.get(i).setX(left + i * SLOT_STRIDE);
		}
	}

	@WrapOperation(
		method = "switchToHoveredGameMode(Lnet/minecraft/client/Minecraft;Lnet/minecraft/client/gui/screens/debug/GameModeSwitcherScreen$GameModeIcon;)V",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/multiplayer/ClientPacketListener;send(Lnet/minecraft/network/protocol/Packet;)V")
	)
	private static void rikka$switchByCommand(ClientPacketListener listener, Packet<?> packet, Operation<Void> original) {
		if (!GameModeCommands.sendAsCommand(listener, packet)) {
			original.call(listener, packet);
		}
	}
}
