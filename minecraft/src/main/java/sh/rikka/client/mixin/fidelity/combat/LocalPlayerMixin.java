package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.llamalad7.mixinextras.sugar.Local;
import com.mojang.authlib.GameProfile;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.phys.HitResult;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.combat.LegacyPick;
import sh.rikka.client.fidelity.combat.LegacyViewRotation;

@Mixin(LocalPlayer.class)
abstract class LocalPlayerMixin extends AbstractClientPlayer {
	@Shadow
	@Final
	protected Minecraft minecraft;

	protected LocalPlayerMixin(ClientLevel level, GameProfile profile) {
		super(level, profile);
	}

	@Override
	public float getViewXRot(float partialTicks) {
		return LegacyViewRotation.overridesLocalView() ? LegacyViewRotation.pitch(this, partialTicks) : super.getViewXRot(partialTicks);
	}

	@ModifyReturnValue(method = "getViewYRot", at = @At("RETURN"))
	private float rikka$legacyViewYRot(float yaw, @Local(argsOnly = true) float partialTicks) {
		return LegacyViewRotation.overridesLocalView() ? LegacyViewRotation.yaw(this, partialTicks) : yaw;
	}

	@WrapOperation(
		method = "raycastHitResult",
		at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;pick(Lnet/minecraft/world/entity/Entity;DDF)Lnet/minecraft/world/phys/HitResult;")
	)
	private HitResult rikka$legacyPick(Entity camera, double blockRange, double entityRange, float partialTicks, Operation<HitResult> original) {
		if (!LegacyPick.applies()) {
			return original.call(camera, blockRange, entityRange, partialTicks);
		}
		return LegacyPick.pick(camera, partialTicks, this.minecraft.gameMode.getPlayerMode(), blockRange, entityRange);
	}
}
