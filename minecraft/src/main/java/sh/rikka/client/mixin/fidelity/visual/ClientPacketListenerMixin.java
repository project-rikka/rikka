package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.protocol.game.ClientboundLoginPacket;
import net.minecraft.network.protocol.game.ClientboundPlayerPositionPacket;
import net.minecraft.network.protocol.game.ClientboundSetDefaultSpawnPositionPacket;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.visual.LegacyTabList;
import sh.rikka.client.fidelity.visual.LoadingScreenReady;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(ClientPacketListener.class)
abstract class ClientPacketListenerMixin {
	@Inject(method = "<init>", at = @At("RETURN"))
	private void rikka$connected(CallbackInfo callback) {
		LegacyTabList.reset();
	}

	@Inject(method = "handleLogin", at = @At("RETURN"))
	private void rikka$joined(ClientboundLoginPacket packet, CallbackInfo callback) {
		LegacyTabList.setMaxPlayers(packet.maxPlayers());
	}

	@Inject(method = "handleMovePlayer", at = @At("RETURN"))
	private void rikka$positioned(ClientboundPlayerPositionPacket packet, CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_18)) {
			rikka$markLoadingReady();
		}
	}

	@Inject(method = "handleSetSpawn", at = @At("RETURN"))
	private void rikka$spawnKnown(ClientboundSetDefaultSpawnPositionPacket packet, CallbackInfo callback) {
		if (ServerVersion.between(ProtocolVersion.v1_18_2, ProtocolVersion.v1_20_2)) {
			rikka$markLoadingReady();
		}
	}

	private static void rikka$markLoadingReady() {
		if (Minecraft.getInstance().gui.screen() instanceof LoadingScreenReady loading) {
			loading.rikka$setReady();
		}
	}
}
