package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.phys.HitResult;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.combat.LegacyPick;

@Mixin(LocalPlayer.class)
abstract class LocalPlayerMixin {
	@Shadow
	@Final
	protected Minecraft minecraft;

	@WrapOperation(
		method = "raycastHitResult",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;pick(Lnet/minecraft/world/entity/Entity;DDF)Lnet/minecraft/world/phys/HitResult;")
	)
	private HitResult rikka$legacyPick(Entity camera, double blockRange, double entityRange, float partialTicks, Operation<HitResult> original) {
		if (!LegacyPick.applies()) {
			return original.call(camera, blockRange, entityRange, partialTicks);
		}
		return LegacyPick.pick(camera, partialTicks, this.minecraft.gameMode.getPlayerMode());
	}
}
