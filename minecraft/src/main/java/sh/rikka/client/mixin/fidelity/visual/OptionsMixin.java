package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.Options;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyVariable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(Options.class)
abstract class OptionsMixin {
	private static final int UNKNOWN_SERVER_RENDER_DISTANCE = 0;

	@ModifyVariable(method = "setServerRenderDistance", at = @At("HEAD"), argsOnly = true)
	private int rikka$serverRenderDistance(int distance) {
		return ServerVersion.atMost(ProtocolVersion.v1_17_1) ? UNKNOWN_SERVER_RENDER_DISTANCE : distance;
	}
}
