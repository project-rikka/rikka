package sh.rikka.client.mixin.fidelity.visual;

import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.player.RemotePlayer;
import net.minecraft.world.entity.Entity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(RemotePlayer.class)
abstract class RemotePlayerMixin {
	private static final double RENDER_DISTANCE_BLOCKS = 64.0;

	@Inject(method = "shouldRenderAtSqrDistance", at = @At("HEAD"), cancellable = true)
	private void rikka$entityRenderDistance(double distance, CallbackInfoReturnable<Boolean> callback) {
		if (ServerVersion.atMost(ProtocolVersion.v1_8)) {
			double size = ((Entity) (Object) this).getBoundingBox().getSize();
			if (Double.isNaN(size)) {
				size = 1.0;
			}

			size *= RENDER_DISTANCE_BLOCKS * Entity.getViewScale();
			callback.setReturnValue(distance < size * size);
		}
	}
}
