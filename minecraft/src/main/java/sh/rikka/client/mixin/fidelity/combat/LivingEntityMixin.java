package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import com.viaversion.viaversion.api.protocol.version.ProtocolVersion;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.InterpolationHandler;
import net.minecraft.world.entity.LinearInterpolationHandler;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.component.SwingAnimation;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import sh.rikka.client.fidelity.combat.EmulatedPackets;
import sh.rikka.client.protocol.ServerVersion;

@Mixin(LivingEntity.class)
abstract class LivingEntityMixin {
	@Inject(method = "swing(Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/item/component/SwingAnimation;Z)Z", at = @At("HEAD"))
	private void rikka$sendSwing(InteractionHand hand, SwingAnimation animation, boolean sendToSwingingEntity, CallbackInfoReturnable<Boolean> callback) {
		if ((Object) this instanceof LocalPlayer && ServerVersion.isTranslated() && !EmulatedPackets.isSwingWithheld()) {
			EmulatedPackets.swing(hand);
		}
	}

	@WrapOperation(method = "drop", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;swing(Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/item/component/SwingAnimation;Z)Z"))
	private boolean rikka$noSwingOnPredictedDrop(LivingEntity entity, InteractionHand hand, SwingAnimation animation, boolean sendToSwingingEntity, Operation<Boolean> original) {
		return !(entity instanceof LocalPlayer && ServerVersion.atMost(ProtocolVersion.v1_14_4)) && original.call(entity, hand, animation, sendToSwingingEntity);
	}

	@WrapOperation(method = "createInterpolationHandler", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/SteppedInterpolationHandler;create(Lnet/minecraft/world/entity/Entity;)Lnet/minecraft/world/entity/InterpolationHandler;"))
	private InterpolationHandler rikka$linearInterpolation(Entity entity, Operation<InterpolationHandler> original) {
		return ServerVersion.isTranslated() ? LinearInterpolationHandler.create(entity) : original.call(entity);
	}

	@WrapOperation(method = "updatingUsingItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/item/ItemStack;isSameItem(Lnet/minecraft/world/item/ItemStack;Lnet/minecraft/world/item/ItemStack;)Z"))
	private boolean rikka$usingTheSameStack(ItemStack held, ItemStack used, Operation<Boolean> original) {
		return ServerVersion.atMost(ProtocolVersion.v1_14_3) ? held == used : original.call(held, used);
	}
}
