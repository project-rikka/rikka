package sh.rikka.client.mixin.fidelity.visual;

import net.minecraft.client.player.LocalPlayer;
import net.minecraft.util.Mth;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import sh.rikka.client.fidelity.movement.LegacyEyeDrop;
import sh.rikka.client.fidelity.visual.LegacyCameraDrop;

@Mixin(LocalPlayer.class)
abstract class LocalPlayerMixin implements LegacyCameraDrop {
	@Unique
	private float rikka$cameraDropOld;
	@Unique
	private float rikka$cameraDrop;

	@Inject(method = "tick", at = @At("RETURN"))
	private void rikka$recordCameraDrop(CallbackInfo callback) {
		this.rikka$cameraDropOld = this.rikka$cameraDrop;
		this.rikka$cameraDrop = ((LegacyEyeDrop) this).rikka$eyeDrop();
	}

	@Override
	public float rikka$cameraDrop(float partialTicks) {
		return Mth.lerp(partialTicks, this.rikka$cameraDropOld, this.rikka$cameraDrop);
	}
}
