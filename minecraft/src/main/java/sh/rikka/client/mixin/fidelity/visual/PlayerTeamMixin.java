package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MutableComponent;
import net.minecraft.world.scores.PlayerTeam;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.visual.LegacyTeamName;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(PlayerTeam.class)
abstract class PlayerTeamMixin {
	@Shadow
	private Component playerPrefix;

	@Shadow
	private Component playerSuffix;

	@Inject(method = "getFormattedName(Lnet/minecraft/network/chat/Component;)Lnet/minecraft/network/chat/MutableComponent;", at = @At("HEAD"), cancellable = true)
	private void rikka$legacyName(Component name, CallbackInfoReturnable<MutableComponent> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_12_2)) {
			callback.setReturnValue(LegacyTeamName.format(this.playerPrefix, name, this.playerSuffix));
		}
	}
}
