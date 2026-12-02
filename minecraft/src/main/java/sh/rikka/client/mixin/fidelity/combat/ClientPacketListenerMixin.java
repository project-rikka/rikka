package sh.rikka.client.mixin.fidelity.combat;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.item.component.SwingAnimation;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import sh.rikka.client.fidelity.combat.EmulatedPackets;

@Mixin(ClientPacketListener.class)
abstract class ClientPacketListenerMixin {
	@WrapOperation(method = "handleSwingAnimation", at = @At(value = "INVOKE", target = "Lnet/minecraft/world/entity/LivingEntity;swing(Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/item/component/SwingAnimation;Z)Z"))
	private boolean rikka$swingFromServerSilently(LivingEntity entity, InteractionHand hand, SwingAnimation animation, boolean sendToSwingingEntity, Operation<Boolean> original) {
		return EmulatedPackets.withoutSwing(() -> original.call(entity, hand, animation, sendToSwingingEntity));
	}
}
