package sh.rikka.client.mixin.camera;

import com.llamalad7.mixinextras.injector.wrapmethod.WrapMethod;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import net.minecraft.client.player.AbstractClientPlayer;
import org.spongepowered.asm.mixin.Mixin;
import sh.rikka.client.mods.camera.CameraHooks;

@Mixin(AbstractClientPlayer.class)
abstract class AbstractClientPlayerFovMixin {
	@WrapMethod(method = "getFieldOfViewModifier")
	private float rikka$fovModifier(boolean firstPerson, float effectScale, Operation<Float> original) {
		return CameraHooks.fovModifier((AbstractClientPlayer) (Object) this, firstPerson, effectScale, original.call(firstPerson, effectScale));
	}
}
