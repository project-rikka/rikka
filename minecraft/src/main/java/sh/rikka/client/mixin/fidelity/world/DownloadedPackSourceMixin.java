package sh.rikka.client.mixin.fidelity.world;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import java.util.Map;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.world.ResourcePackHeaders;

@Mixin(targets = "net.minecraft.client.resources.server.DownloadedPackSource$4")
abstract class DownloadedPackSourceMixin {
	@ModifyReturnValue(method = "createDownloadHeaders", at = @At("RETURN"))
	private Map<String, String> rikka$sendServerVersionHeaders(Map<String, String> headers) {
		return ResourcePackHeaders.forServer(headers);
	}
}
