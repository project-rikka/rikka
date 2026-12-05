package sh.rikka.client.mixin.mechanic;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import net.minecraft.client.player.LocalPlayer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Slice;
import sh.rikka.client.mods.mechanic.MechanicHooks;

@Mixin(LocalPlayer.class)
abstract class LocalPlayerMixin {
	@ModifyExpressionValue(
		method = "aiStep",
		slice = @Slice(from = @At(value = "INVOKE", target = "Lnet/minecraft/client/Options;sprintWindow()Lnet/minecraft/client/OptionInstance;")),
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/OptionInstance;get()Ljava/lang/Object;", ordinal = 0)
	)
	private Object rikka$sprintWindow(Object window) {
		return MechanicHooks.sprintWindow((Integer) window);
	}

	@ModifyExpressionValue(method = "aiStep", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/player/Abilities;getFlyingSpeed()F"))
	private float rikka$verticalFlyBoost(float speed) {
		return MechanicHooks.flyingSpeed((LocalPlayer) (Object) this, speed);
	}
}
