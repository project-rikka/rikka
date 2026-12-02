package sh.rikka.client.mixin.fidelity.movement;

import com.mojang.authlib.GameProfile;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.player.RemotePlayer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(RemotePlayer.class)
abstract class RemotePlayerMixin extends AbstractClientPlayer {
	protected RemotePlayerMixin(ClientLevel level, GameProfile profile) {
		super(level, profile);
	}

	@Inject(method = "updatePlayerPose", at = @At("HEAD"))
	private void rikka$legacyClientSidePose(CallbackInfo callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_13_2)) {
			super.updatePlayerPose();
		}
	}
}
